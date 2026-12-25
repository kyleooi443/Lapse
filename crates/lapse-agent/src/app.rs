//! Lapse on this computer: its data, its background jobs, and what the two programs do with them.

use crate::desk::{Action, Before, Desk, Outcome, Snapshot};
use crate::disk::{Popup, SystemDisk, Watched, load_folders, save_folders};
use crate::engine::{Ask, Engine, next_run};
use crate::system::{self, Jobs};
use chrono::{DateTime, Utc};
use lapse_core::clock::{Clock, SystemClock};
use lapse_platform::{ApprovedDir, Rejection, real_path};
use lapse_storage::Store;
use serde::Serialize;
use std::collections::HashSet;
use std::error::Error;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub struct App {
    pub jobs: Jobs,
    home: PathBuf,
    test_home: Option<PathBuf>,
}

/// Everything the window shows.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Window {
    #[serde(flatten)]
    pub snapshot: Snapshot,
    pub folders: Vec<WatchedFolder>,
    /// Whether the system starts Lapse for these folders.
    pub watching: bool,
    pub ask_new: bool,
    pub remind: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchedFolder {
    pub id: String,
    pub name: String,
    /// Where it is, as the user knows it.
    pub place: String,
    /// Why Lapse cannot look inside, as a sentence.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// Windows can wait for 64 things at once, and Lapse needs a few for itself.
const MAX_FOLDERS: usize = 20;

impl App {
    /// `test_home` keeps everything in one folder, away from the real data.
    pub fn locate(test_home: Option<&Path>) -> Result<Self> {
        let home = real_path(&std::env::home_dir().ok_or("no home folder")?)?;
        let test_home = test_home.map(real_path).transpose()?;
        let jobs = Jobs::locate(&home, test_home.as_deref());
        fs::create_dir_all(&jobs.data)?;
        Ok(Self {
            jobs,
            home,
            test_home,
        })
    }

    pub fn store(&self) -> Result<Store> {
        Ok(Store::open(&self.jobs.data.join("lapse.db"))?)
    }

    pub fn downloads(&self) -> PathBuf {
        match &self.test_home {
            Some(dir) => dir.join("Downloads"),
            None => lapse_platform::downloads().unwrap_or_else(|| self.home.join("Downloads")),
        }
    }

    /// Asks about files added to `folders` from now on. Without them it uses the ones from before,
    /// or Downloads. `program` is what the system starts. Without `demo`, the earlier choice stays.
    pub fn turn_on(
        &self,
        program: &Path,
        folders: Option<&[PathBuf]>,
        demo: Option<bool>,
    ) -> Result<()> {
        let program = real_path(program)?;
        if is_temporary(&program) {
            return Err(system::MOVE_FIRST.into());
        }
        // Turning a job off stops its run, so wait for a better moment than half way.
        let _no_run = self.no_run()?;
        let mut store = self.store()?;
        let old = load_folders(&store)?;
        let dirs = match folders {
            Some(paths) => self.approve_all(paths)?,
            None if old.is_empty() => self.approve_all(&[self.downloads()])?,
            None => old.iter().map(|folder| self.renew(&folder.dir)).collect(),
        };
        // Installing again while it is on must not skip files that still wait for an answer.
        let kept: &[Watched] = if self.jobs.is_on() { &old } else { &[] };
        self.recover(&old)?;
        save_folders(&mut store, &combine(&[], dirs, kept)?)?;
        if let Some(demo) = demo {
            store.set_setting("demo", if demo { "true" } else { "false" })?;
        }
        self.start_jobs(&mut store, &program)
    }

    /// Also asks about files that arrive in `paths` from now on. Adds all of them or none.
    pub fn add_folders(&self, paths: &[PathBuf]) -> Result<()> {
        let new = self.approve_all(paths)?;
        let _no_run = self.no_run()?;
        let mut store = self.store()?;
        let old = self.folders(&store)?;
        let folders = combine(&old, new, &old)?;
        self.change_folders(&mut store, &old, &folders)
    }

    /// Leaves the folder alone from now on. Its files stay, and their schedules are cancelled.
    pub fn remove_folder(&self, id: &str) -> Result<()> {
        let _no_run = self.no_run()?;
        let mut store = self.store()?;
        let old = self.folders(&store)?;
        let folders: Vec<_> = old
            .iter()
            .filter(|f| folder_id(&f.dir) != id)
            .cloned()
            .collect();
        if folders.is_empty() {
            return Err("Lapse needs one folder to watch. Choose Stop watching instead.".into());
        }
        if folders.len() == old.len() {
            return Ok(());
        }
        self.change_folders(&mut store, &old, &folders)
    }

    /// The watched folders. Before Lapse was ever turned on, that is Downloads.
    fn folders(&self, store: &Store) -> Result<Vec<Watched>> {
        let folders = load_folders(store)?;
        if !folders.is_empty() {
            return Ok(folders);
        }
        let downloads = self.approve(&self.downloads()).into_iter().collect();
        combine(&[], downloads, &[])
    }

    fn change_folders(&self, store: &mut Store, old: &[Watched], new: &[Watched]) -> Result<()> {
        self.recover(old)?;
        save_folders(store, new)?;
        // While Lapse is off, it stays off.
        match store.setting("program")? {
            Some(program) if self.jobs.is_on() => self.start_jobs(store, Path::new(&program)),
            _ => Ok(()),
        }
    }

    /// Puts files back that a crash left half way, while their folder is still known.
    fn recover(&self, folders: &[Watched]) -> io::Result<()> {
        self.system_disk(folders.to_vec()).recover()
    }

    fn approve_all(&self, paths: &[PathBuf]) -> Result<Vec<ApprovedDir>> {
        paths.iter().map(|path| self.approve(path)).collect()
    }

    fn approve(&self, path: &Path) -> Result<ApprovedDir> {
        let name = folder_name(path);
        let path = real_path(path).map_err(|e| refusal(&name, &Rejection::Io(e)))?;
        // Windows users can keep their Downloads folder on another drive.
        let is_downloads = real_path(&self.downloads()).is_ok_and(|usual| usual == path);
        if !is_downloads && !is_allowed(&path, &self.home) {
            return Err(format!(
                "Lapse cannot watch “{name}”. Choose a folder of your own, such as Desktop."
            )
            .into());
        }
        Ok(ApprovedDir::approve(&path).map_err(|e| refusal(&name, &e))?)
    }

    /// A folder that was deleted and made again has another id. If there is none now, it may
    /// come back later.
    fn renew(&self, dir: &ApprovedDir) -> ApprovedDir {
        self.approve(&dir.path).unwrap_or_else(|_| dir.clone())
    }

    fn start_jobs(&self, store: &mut Store, program: &Path) -> Result<()> {
        let mut command = vec![utf8(program)?, "run"];
        if let Some(dir) = &self.test_home {
            command.extend(["--home", utf8(dir)?]);
        }
        let folders = load_folders(store)?;
        let folders: Vec<&Path> = folders.iter().map(|f| f.dir.path.as_path()).collect();
        self.stop_jobs()?;
        // First, because on Windows the new program checks that it is the right one.
        store.set_setting("program", utf8(program)?)?;
        self.jobs.install(&command, &folders)?;
        self.refresh_timer(store)
    }

    /// The system starts Lapse by its path, so a moved app has to tell it the new one.
    fn follow_move(&self, store: &mut Store, program: &Path) -> Result<()> {
        let old = store.setting("program")?;
        if !self.jobs.is_on() || !has_moved(old.as_deref().map(Path::new), program) {
            return Ok(());
        }
        // While Lapse asks something, try again at the next look.
        let Some(_no_run) = self.try_lock("run")? else {
            return Ok(());
        };
        self.start_jobs(store, program)
    }

    /// Whether the system starts Lapse, and Lapse is still where the system looks for it.
    fn is_watching(&self, store: &Store) -> Result<bool> {
        let program = store.setting("program")?;
        Ok(self.jobs.is_on() && program.is_none_or(|path| Path::new(&path).exists()))
    }

    /// No questions and no removals until it is turned on again. Files and choices stay.
    pub fn turn_off(&self) -> Result<()> {
        let _no_run = self.no_run()?;
        self.stop_jobs()
    }

    /// A run that ends right now may still be setting the timer.
    fn stop_jobs(&self) -> Result<()> {
        let _one_at_a_time = self.lock("timer")?;
        Ok(self.jobs.uninstall()?)
    }

    /// One start by macOS: look, ask, act, set the next start, stop.
    #[cfg(target_os = "macos")]
    pub fn run(&self) -> Result<()> {
        let mut asked = HashSet::new();
        loop {
            let before = self.changed_at()?;
            self.look(&mut asked)?;
            self.refresh_timer(&self.store()?)?;
            // macOS does not start Lapse again for a file that arrives while it still runs.
            if !self.jobs.is_on() || self.changed_at()? == before {
                return Ok(());
            }
        }
    }

    /// When a file was last added to, renamed in or taken out of each folder.
    #[cfg(target_os = "macos")]
    fn changed_at(&self) -> Result<Vec<Option<std::time::SystemTime>>> {
        let folders = load_folders(&self.store()?)?;
        let time = |f: &Watched| fs::metadata(&f.dir.path).and_then(|m| m.modified()).ok();
        Ok(folders.iter().map(time).collect())
    }

    /// Whether `program` is the one that should wait in the background.
    #[cfg(windows)]
    fn is_wanted(&self, program: &Path) -> Result<bool> {
        let wanted = self.store()?.setting("program")?;
        Ok(self.jobs.is_on() && wanted.as_deref() == Some(utf8(program)?))
    }

    /// Windows starts this at sign-in. It looks, asks and acts, then sleeps until a file or a
    /// deadline comes.
    #[cfg(windows)]
    pub fn run(&self) -> Result<()> {
        use crate::system::{Changes, Signals, Woken};
        let me = real_path(&std::env::current_exe()?)?;
        // A second one waits here until the first has stopped.
        let _only_one = loop {
            if let Some(lock) = self.try_lock("watch")? {
                break lock;
            }
            if !self.is_wanted(&me)? {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(500));
        };
        let signals = Signals::new(&self.jobs)?;
        let mut changes: Vec<(PathBuf, Changes)> = vec![];
        loop {
            // The signal to stop is lost if it came before this program listened for it.
            if !self.is_wanted(&me)? {
                return Ok(());
            }
            let folders = load_folders(&self.store()?)?;
            // Listens before it looks, so a file that arrives meanwhile is not missed. If a
            // folder is gone for a while, it tries again.
            changes.retain(|(_, change)| change.listen().is_ok());
            for Watched { dir, .. } in &folders {
                if !changes.iter().any(|(path, _)| *path == dir.path)
                    && let Ok(change) = Changes::new(&dir.path)
                {
                    changes.push((dir.path.clone(), change));
                }
            }
            let next = self.look(&mut HashSet::new()).and_then(|()| {
                let store = self.store()?;
                let remind = is_true(store.setting("remind")?);
                Ok(next_run(&store, SystemClock.now(), remind)?)
            });
            let minute = Duration::from_secs(60);
            let time = match next {
                // Looks at the clock every minute, because sleep and a new date stretch a wait.
                Ok(Some(at)) => {
                    let left = (at - SystemClock.now()).to_std().unwrap_or_default();
                    Some(left.clamp(Duration::from_millis(500), minute))
                }
                Ok(None) if changes.len() == folders.len() => None,
                Ok(None) => Some(minute),
                Err(error) => {
                    self.log(&error.to_string());
                    Some(minute)
                }
            };
            if signals.wait(changes.iter().map(|(_, change)| change), time) == Woken::Stop {
                return Ok(());
            }
            // One download changes the folder many times.
            std::thread::sleep(Duration::from_millis(500));
        }
    }

    /// A background program has no window to write errors to.
    #[cfg(windows)]
    fn log(&self, text: &str) {
        use std::io::Write;
        let path = self.jobs.data.join("lapse.log");
        if let Ok(mut file) = File::options().create(true).append(true).open(path) {
            let _ = writeln!(file, "{} {text}", Utc::now().to_rfc3339());
        }
    }

    fn look(&self, asked: &mut HashSet<Vec<u8>>) -> Result<()> {
        // Not locked while it waits for a download to finish, so the window keeps working.
        while self.look_once(asked)? {
            std::thread::sleep(Duration::from_secs(1));
            if !self.jobs.is_on() {
                break;
            }
        }
        Ok(())
    }

    /// Returns whether to look again soon.
    fn look_once(&self, asked: &mut HashSet<Vec<u8>>) -> Result<bool> {
        let _only_one = self.lock("run")?;
        let mut store = self.store()?;
        let disk = self.disk(&store)?;
        disk.recover()?;
        #[cfg(debug_assertions)]
        if self.jobs.data.join("answers").exists() {
            let ask = &crate::disk::Scripted(self.jobs.data.clone());
            return run_engine(&mut store, &disk, ask, asked);
        }
        run_engine(&mut store, &disk, &Popup, asked)
    }

    /// `program` is the background part that belongs to this window.
    pub fn window(&self, program: &Path) -> Result<Window> {
        let mut store = self.store()?;
        if let Ok(program) = real_path(program) {
            self.follow_move(&mut store, &program)?;
        }
        let mut window = Window {
            snapshot: Snapshot {
                files: vec![],
                history: vec![],
                paused: store.paused()?,
            },
            folders: vec![],
            watching: self.is_watching(&store)?,
            ask_new: ask_new(&store)?,
            remind: is_true(store.setting("remind")?),
        };
        let folders = self.folders(&store)?;
        window.folders = folders.iter().map(|f| self.describe(&f.dir)).collect();
        if let Ok(disk) = self.disk(&store) {
            // While a run is active, this is its job.
            if let Some(_only_one) = self.try_lock("run")? {
                disk.recover()?;
                store.reconcile(&SystemClock)?;
            }
            let snapshot = desk(&mut store, &disk).snapshot();
            window.snapshot = snapshot.map_err(|error| match error {
                lapse_storage::Error::Io(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                    system::NO_ACCESS.into()
                }
                error => Box::<dyn Error>::from(error),
            })?;
        }
        Ok(window)
    }

    pub fn act(
        &self,
        action: Action,
        ids: &[String],
        until: Option<DateTime<Utc>>,
    ) -> Result<Outcome> {
        // Moving files is for one program at a time, so a run cannot mistake it for a crash.
        let _only_one = match action {
            Action::Trash => Some(self.no_run()?),
            _ => None,
        };
        let mut store = self.store()?;
        let disk = self.disk(&store)?;
        let outcome = desk(&mut store, &disk).act(action, ids, until)?;
        if let Some(path) = &outcome.locked_in_trash {
            system::reveal(path)?;
        }
        self.refresh_timer(&store)?;
        Ok(outcome)
    }

    pub fn undo(&self, before: &[Before]) -> Result<Outcome> {
        let mut store = self.store()?;
        let disk = self.disk(&store)?;
        let outcome = desk(&mut store, &disk).undo(before)?;
        self.refresh_timer(&store)?;
        Ok(outcome)
    }

    pub fn set_paused(&self, paused: bool) -> Result<()> {
        let mut store = self.store()?;
        store.set_paused(paused)?;
        self.refresh_timer(&store)
    }

    pub fn set_ask_new(&self, ask: bool) -> Result<()> {
        let value = if ask { "true" } else { "false" };
        Ok(self.store()?.set_setting("ask_new", value)?)
    }

    pub fn set_remind(&self, on: bool) -> Result<()> {
        let mut store = self.store()?;
        store.set_setting("remind", if on { "true" } else { "false" })?;
        // Reminders come earlier than deadlines.
        self.refresh_timer(&store)
    }

    /// Fails before Lapse was ever turned on.
    fn disk(&self, store: &Store) -> Result<SystemDisk> {
        let folders = load_folders(store)?;
        if folders.is_empty() {
            return Err("not installed".into());
        }
        Ok(self.system_disk(folders))
    }

    fn system_disk(&self, folders: Vec<Watched>) -> SystemDisk {
        SystemDisk {
            folders,
            staging: self.jobs.data.join("staging"),
        }
    }

    fn describe(&self, dir: &ApprovedDir) -> WatchedFolder {
        let name = folder_name(&dir.path);
        let place = match dir.path.strip_prefix(&self.home) {
            Ok(inside) if cfg!(target_os = "macos") => Path::new("~").join(inside),
            _ => dir.path.clone(),
        };
        let problem = match fs::read_dir(&dir.path) {
            Err(error) => Some(refusal(&name, &Rejection::Io(error))),
            // Another folder is in its place now.
            Ok(_) if ApprovedDir::approve(&dir.path).is_ok_and(|now| now != *dir) => {
                Some("This folder was replaced. Add it again to keep watching it.".into())
            }
            Ok(_) => None,
        };
        WatchedFolder {
            id: folder_id(dir),
            name,
            place: place.to_string_lossy().into_owned(),
            problem,
        }
    }

    /// Both programs set the timer, so read the deadlines and set it as one step.
    fn refresh_timer(&self, store: &Store) -> Result<()> {
        let _one_at_a_time = self.lock("timer")?;
        let next = if self.jobs.is_on() {
            next_run(store, SystemClock.now(), is_true(store.setting("remind")?))?
        } else {
            None
        };
        Ok(self.jobs.wake_at(next)?)
    }

    /// Fails while a run waits for an answer. A run that is only busy ends within a moment.
    fn no_run(&self) -> Result<File> {
        let give_up = Instant::now() + Duration::from_secs(2);
        loop {
            if let Some(lock) = self.try_lock("run")? {
                return Ok(lock);
            }
            if Instant::now() > give_up {
                return Err("Lapse is asking about another file. Answer that first.".into());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn lock_file(&self, name: &str) -> io::Result<File> {
        File::create(self.jobs.data.join(format!("{name}.lock")))
    }

    /// The lock ends when the file is dropped, even after a crash.
    fn lock(&self, name: &str) -> io::Result<File> {
        let file = self.lock_file(name)?;
        file.lock()?;
        Ok(file)
    }

    fn try_lock(&self, name: &str) -> io::Result<Option<File>> {
        let file = self.lock_file(name)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(file)),
            Err(fs::TryLockError::WouldBlock) => Ok(None),
            Err(fs::TryLockError::Error(e)) => Err(e),
        }
    }
}

fn run_engine(
    store: &mut Store,
    disk: &SystemDisk,
    ask: &impl Ask,
    asked: &mut HashSet<Vec<u8>>,
) -> Result<bool> {
    let clock = &SystemClock;
    let ask_new = ask_new(store)?;
    let remind = is_true(store.setting("remind")?);
    let demo = is_true(store.setting("demo")?);
    let mut engine = Engine {
        store,
        clock,
        disk,
        ask,
        ask_new,
        remind,
        demo,
    };
    Ok(engine.run(asked)?)
}

fn desk<'a>(store: &'a mut Store, disk: &'a SystemDisk) -> Desk<'a, SystemClock, SystemDisk> {
    Desk {
        store,
        clock: &SystemClock,
        disk,
    }
}

/// On unless the user turned it off.
fn ask_new(store: &Store) -> Result<bool> {
    Ok(store.setting("ask_new")?.as_deref() != Some("false"))
}

fn is_true(value: Option<String>) -> bool {
    value.as_deref() == Some("true")
}

fn utf8(path: &Path) -> Result<&str> {
    path.to_str().ok_or("path is not valid UTF-8".into())
}

/// Whether the system has to be told about `program`, the copy of Lapse that is open now.
fn has_moved(registered: Option<&Path>, program: &Path) -> bool {
    registered != Some(program) && program.exists() && !is_temporary(program)
}

/// macOS opens an app straight from a download at a made-up path, and Windows opens a program
/// inside a zip from the temporary folder. Both are gone soon.
fn is_temporary(program: &Path) -> bool {
    program.iter().any(|part| part == "AppTranslocation")
        || cfg!(windows)
            && real_path(&std::env::temp_dir()).is_ok_and(|temp| program.starts_with(temp))
}

/// `old` folders followed by `new` ones. A folder that is in `known` keeps its start, and the
/// others start now.
fn combine(old: &[Watched], new: Vec<ApprovedDir>, known: &[Watched]) -> Result<Vec<Watched>> {
    let now = Utc::now();
    let mut folders = old.to_vec();
    for dir in new {
        let same = known.iter().find(|f| f.dir.id == dir.id);
        let since = same.map_or(now, |f| f.since);
        let place = folders
            .iter()
            .position(|f| f.dir.id == dir.id || f.dir.path == dir.path);
        let folder = Watched { dir, since };
        match place {
            Some(at) => folders[at] = folder,
            None => folders.push(folder),
        }
    }
    if folders.len() > MAX_FOLDERS {
        return Err(format!("Lapse can watch up to {MAX_FOLDERS} folders.").into());
    }
    Ok(folders)
}

fn folder_id(dir: &ApprovedDir) -> String {
    let (id, (seconds, nanos)) = (&dir.id, dir.id.created);
    format!("{} {} {seconds} {nanos}", id.volume_uuid, id.inode)
}

fn folder_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

/// Why Lapse cannot watch a folder, and what to do.
fn refusal(name: &str, rejection: &Rejection) -> String {
    match rejection {
        Rejection::CloudManaged => {
            let cloud = if cfg!(windows) { "OneDrive" } else { "iCloud" };
            format!(
                "“{name}” is kept in {cloud}. Lapse only watches folders that stay on this computer."
            )
        }
        Rejection::UnsupportedVolume => format!(
            "“{name}” is on a drive that Lapse cannot use. Choose a folder on this computer's own drive."
        ),
        Rejection::Io(e) if e.kind() == io::ErrorKind::PermissionDenied => system::NO_ACCESS.into(),
        Rejection::Io(e) if e.kind() == io::ErrorKind::NotFound => {
            format!("Lapse cannot find “{name}”. It may have been moved, renamed or deleted.")
        }
        _ => format!("Lapse cannot watch “{name}”. Choose a different folder."),
    }
}

/// A whole home folder is too broad to watch, and the system's folders are not the user's.
fn is_allowed(folder: &Path, home: &Path) -> bool {
    // On Windows, people keep files on another drive too.
    let drive = |path: &Path| path.components().next().map(|c| c.as_os_str().to_owned());
    if cfg!(windows) && drive(folder) != drive(home) {
        return folder.file_name().is_some();
    }
    folder != home
        && folder.starts_with(home)
        && !folder.starts_with(home.join("Library"))
        && !folder.starts_with(home.join("AppData"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moved_app_is_noticed_but_a_temporary_place_is_not_used() {
        // Not in the temporary folder, which counts as a place that is gone soon on Windows.
        let test = std::env::current_exe().unwrap();
        let temp = tempfile::tempdir_in(test.parent().unwrap()).unwrap();
        let place = |dir: &str| {
            let dir = temp.path().join(dir);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("lapse-agent"), "").unwrap();
            dir.join("lapse-agent")
        };
        let (old, new) = (place("old"), place("new"));
        assert!(!has_moved(Some(&new), &new));
        assert!(has_moved(Some(&old), &new));
        assert!(has_moved(None, &new));
        // Opened straight from the download, or already moved again while open.
        assert!(!has_moved(Some(&old), &place("AppTranslocation/1/d")));
        assert!(!has_moved(Some(&old), &temp.path().join("gone")));
    }

    #[test]
    fn broad_or_system_folders_are_refused() {
        let home = Path::new("/Users/me");
        assert!(is_allowed(Path::new("/Users/me/Downloads"), home));
        for folder in [
            "/Users/me",
            "/Users",
            "/",
            "/Applications",
            "/Users/me/Library/Mail",
        ] {
            assert!(!is_allowed(Path::new(folder), home), "{folder}");
        }
        assert!(!is_allowed(Path::new("/Users/meow/Downloads"), home));
    }

    /// Lapse on a temporary folder, with no background jobs. The `answers` file keeps popups away.
    fn quiet(temp: &Path) -> (App, PathBuf) {
        let app = App::locate(Some(temp)).unwrap();
        fs::write(app.jobs.data.join("answers"), "").unwrap();
        fs::create_dir(app.downloads()).unwrap();
        let dir = ApprovedDir::approve(&app.downloads()).unwrap();
        let folders = combine(&[], vec![dir.clone()], &[]).unwrap();
        save_folders(&mut app.store().unwrap(), &folders).unwrap();
        (app, dir.path)
    }

    #[test]
    fn a_file_that_never_stops_changing_does_not_lock_the_window_out() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let temp = tempfile::tempdir().unwrap();
        let (app, folder) = quiet(temp.path());
        // Counts as turned on, but the system does not know about it.
        #[cfg(target_os = "macos")]
        {
            fs::create_dir(&app.jobs.agents).unwrap();
            fs::write(app.jobs.agents.join("dev.lapse.test.plist"), "").unwrap();
        }
        let done = AtomicBool::new(false);
        let growing = folder.join("recording.mp4");
        fs::write(&growing, "x").unwrap();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    fs::write(&growing, "x").unwrap();
                    std::thread::sleep(Duration::from_millis(100));
                }
            });
            let run = scope.spawn(|| app.look(&mut HashSet::new()).map_err(|e| e.to_string()));
            std::thread::sleep(Duration::from_millis(300));
            let start = Instant::now();
            let mut free = false;
            while !free && start.elapsed() < Duration::from_secs(5) {
                free = app.no_run().is_ok();
                std::thread::sleep(Duration::from_millis(20));
            }
            done.store(true, Ordering::Relaxed);
            run.join().unwrap().unwrap();
            assert!(free, "the window could not move or turn off anything");
        });
    }

    /// `quiet`, with a home folder of its own that holds two more folders.
    fn at_home(temp: &Path) -> (App, PathBuf, PathBuf) {
        let (mut app, _) = quiet(temp);
        app.home = real_path(temp).unwrap();
        let folders = ["Desktop", "Notes"].map(|name| app.home.join(name));
        for folder in &folders {
            fs::create_dir(folder).unwrap();
        }
        let [desktop, notes] = folders;
        (app, desktop, notes)
    }

    fn names(app: &App) -> Vec<String> {
        let window = app.window(Path::new("nowhere")).unwrap();
        window.folders.into_iter().map(|f| f.name).collect()
    }

    fn id_of(app: &App, name: &str) -> String {
        let folders = app.window(Path::new("nowhere")).unwrap().folders;
        folders.into_iter().find(|f| f.name == name).unwrap().id
    }

    #[test]
    fn folders_can_be_added_and_removed() {
        let temp = tempfile::tempdir().unwrap();
        let (app, desktop, notes) = at_home(temp.path());
        app.add_folders(&[desktop.clone(), notes]).unwrap();
        // The same folder twice stays one folder.
        app.add_folders(&[desktop]).unwrap();
        assert_eq!(names(&app), ["Downloads", "Desktop", "Notes"]);
        app.remove_folder(&id_of(&app, "Downloads")).unwrap();
        app.remove_folder("not a folder").unwrap();
        app.remove_folder(&id_of(&app, "Notes")).unwrap();
        assert_eq!(names(&app), ["Desktop"]);
        assert!(app.remove_folder(&id_of(&app, "Desktop")).is_err());
        assert_eq!(names(&app), ["Desktop"]);
        assert!(!app.jobs.is_on(), "changing folders must not turn Lapse on");
    }

    #[test]
    fn a_run_that_is_only_busy_is_waited_for() {
        let temp = tempfile::tempdir().unwrap();
        let (app, desktop, _) = at_home(temp.path());
        let run = app.lock("run").unwrap();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(400));
                drop(run);
            });
            app.add_folders(std::slice::from_ref(&desktop)).unwrap();
        });
        // One that waits for an answer is not.
        let _asking = app.lock("run").unwrap();
        assert!(app.add_folders(&[desktop]).is_err());
    }

    /// launchctl fails for a job file that goes away while a run is loading it.
    #[cfg(target_os = "macos")]
    #[test]
    fn stopping_waits_until_the_timer_is_set() {
        let temp = tempfile::tempdir().unwrap();
        let (mut app, _, _) = at_home(temp.path());
        app.jobs.label = "dev.lapse.test.stop".into();
        fs::create_dir_all(&app.jobs.agents).unwrap();
        let timer = app.jobs.agents.join("dev.lapse.test.stop.timer.plist");
        fs::write(&timer, "").unwrap();
        let setting = app.lock("timer").unwrap();
        std::thread::scope(|scope| {
            let stop = scope.spawn(|| app.turn_off().unwrap());
            std::thread::sleep(Duration::from_millis(400));
            assert!(timer.exists());
            drop(setting);
            stop.join().unwrap();
        });
        assert!(!timer.exists());
    }

    #[test]
    fn before_the_first_start_downloads_is_already_chosen() {
        let temp = tempfile::tempdir().unwrap();
        let (app, desktop, _) = at_home(temp.path());
        app.store().unwrap().set_folders(&[], &SystemClock).unwrap();
        assert_eq!(names(&app), ["Downloads"]);
        app.add_folders(&[desktop]).unwrap();
        assert_eq!(names(&app), ["Downloads", "Desktop"]);
    }

    #[test]
    fn adding_a_folder_does_not_forget_files_that_wait() {
        let temp = tempfile::tempdir().unwrap();
        let (app, desktop, _) = at_home(temp.path());
        let before = load_folders(&app.store().unwrap()).unwrap()[0].since;
        app.add_folders(&[desktop, app.downloads()]).unwrap();
        let folders = load_folders(&app.store().unwrap()).unwrap();
        assert_eq!(folders[0].since, before);
        assert!(folders[1].since > before);
    }

    #[test]
    fn one_refused_folder_adds_none_and_is_named() {
        let temp = tempfile::tempdir().unwrap();
        let (app, desktop, _) = at_home(temp.path());
        for bad in [app.home.clone(), app.home.join("gone")] {
            let error = app
                .add_folders(&[desktop.clone(), bad.clone()])
                .unwrap_err();
            assert!(error.to_string().contains(&folder_name(&bad)), "{error}");
        }
        assert_eq!(names(&app), ["Downloads"]);
        let many: Vec<_> = (0..MAX_FOLDERS)
            .map(|n| app.home.join(n.to_string()))
            .collect();
        many.iter().for_each(|dir| fs::create_dir(dir).unwrap());
        assert!(app.add_folders(&many).is_err());
        assert_eq!(names(&app), ["Downloads"]);
    }

    #[test]
    fn a_missing_or_replaced_folder_is_explained_and_can_be_added_again() {
        let temp = tempfile::tempdir().unwrap();
        let (app, desktop, notes) = at_home(temp.path());
        app.add_folders(&[desktop.clone(), notes.clone()]).unwrap();
        let problems = || -> Vec<bool> {
            let folders = app.window(Path::new("nowhere")).unwrap().folders;
            folders.iter().map(|f| f.problem.is_some()).collect()
        };
        assert_eq!(problems(), [false; 3]);
        fs::rename(&desktop, app.home.join("Old desktop")).unwrap();
        fs::remove_dir(&notes).unwrap();
        fs::create_dir(&desktop).unwrap();
        assert_eq!(problems(), [false, true, true]);
        app.add_folders(&[desktop]).unwrap();
        app.remove_folder(&id_of(&app, "Notes")).unwrap();
        assert_eq!(problems(), [false, false]);
    }

    #[cfg(windows)]
    #[test]
    fn another_drive_can_be_watched_but_not_all_of_it() {
        let home = Path::new(r"C:\Users\me");
        assert!(is_allowed(Path::new(r"D:\Files"), home));
        assert!(!is_allowed(Path::new(r"D:\"), home));
        assert!(!is_allowed(Path::new(r"C:\Windows"), home));
        assert!(!is_allowed(Path::new(r"C:\Users\me\AppData\Local"), home));
    }
}
