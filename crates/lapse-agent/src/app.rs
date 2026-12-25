//! Lapse on this computer: its data, its background jobs, and what the two programs do with them.

use crate::desk::{Action, Before, Desk, Outcome, Snapshot};
use crate::disk::{Popup, SystemDisk, load_folder, save_folder};
use crate::engine::{Ask, Engine, next_run};
use crate::system::{self, Jobs};
use chrono::{DateTime, Utc};
use lapse_core::clock::{Clock, SystemClock};
use lapse_platform::{ApprovedDir, real_path};
use lapse_storage::Store;
use serde::Serialize;
use std::collections::HashSet;
use std::error::Error;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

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
    /// The name of the watched folder.
    pub folder: Option<String>,
    /// Whether macOS starts Lapse for this folder.
    pub watching: bool,
    pub ask_new: bool,
    pub remind: bool,
}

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

    /// Asks about files added to `folder` from now on. `program` is what macOS starts.
    /// Without `demo`, the earlier choice stays.
    pub fn turn_on(&self, program: &Path, folder: &Path, demo: Option<bool>) -> Result<()> {
        let folder = real_path(folder)?;
        // Windows users can keep their Downloads folder on another drive.
        let is_downloads = real_path(&self.downloads()).is_ok_and(|usual| usual == folder);
        if !is_downloads && !is_allowed(&folder, &self.home) {
            return Err("choose a folder inside your home folder, such as Downloads".into());
        }
        let approved =
            ApprovedDir::approve(&folder).map_err(|e| format!("cannot use it: {e:?}"))?;
        let program = real_path(program)?;
        if is_temporary(&program) {
            return Err(system::MOVE_FIRST.into());
        }

        // Turning a job off stops its run, so wait for a better moment than half way.
        let _no_run = self.no_run()?;
        let mut store = self.store()?;
        // Installing again while it is on must not skip files that still wait for an answer.
        let same = load_folder(&store)?.is_some_and(|old| old.id == approved.id);
        if !same || !self.jobs.is_on() {
            store.set_setting("installed_at", &Utc::now().to_rfc3339())?;
        }
        save_folder(&mut store, &approved)?;
        if let Some(demo) = demo {
            store.set_setting("demo", if demo { "true" } else { "false" })?;
        }

        self.start_jobs(&mut store, &program, &approved.path)
    }

    fn start_jobs(&self, store: &mut Store, program: &Path, folder: &Path) -> Result<()> {
        let mut command = vec![utf8(program)?, "run"];
        if let Some(dir) = &self.test_home {
            command.extend(["--home", utf8(dir)?]);
        }
        self.jobs.uninstall()?;
        self.jobs.install(&command, folder)?;
        store.set_setting("program", utf8(program)?)?;
        self.refresh_timer(store)
    }

    /// The system starts Lapse by its path, so a moved app has to tell it the new one.
    fn follow_move(&self, store: &mut Store, program: &Path) -> Result<()> {
        let old = store.setting("program")?;
        if !self.jobs.is_on() || !has_moved(old.as_deref().map(Path::new), program) {
            return Ok(());
        }
        // While Lapse asks something, try again at the next look.
        let (Some(_no_run), Some(folder)) = (self.try_lock("run")?, load_folder(store)?) else {
            return Ok(());
        };
        self.start_jobs(store, program, &folder.path)
    }

    /// Whether the system starts Lapse, and Lapse is still where the system looks for it.
    fn is_watching(&self, store: &Store) -> Result<bool> {
        let program = store.setting("program")?;
        Ok(self.jobs.is_on() && program.is_none_or(|path| Path::new(&path).exists()))
    }

    /// No questions and no removals until it is turned on again. Files and choices stay.
    pub fn turn_off(&self) -> Result<()> {
        let _no_run = self.no_run()?;
        Ok(self.jobs.uninstall()?)
    }

    /// One start by macOS: look, ask, act, set the next start, stop.
    #[cfg(target_os = "macos")]
    pub fn run(&self) -> Result<()> {
        self.look()?;
        self.refresh_timer(&self.store()?)
    }

    /// Windows starts this at sign-in. It looks, asks and acts, then sleeps until a file or a
    /// deadline comes.
    #[cfg(windows)]
    pub fn run(&self) -> Result<()> {
        use crate::system::{Changes, Signals, Woken};
        // A second one waits here until the first has stopped.
        let _only_one = self.lock("watch")?;
        let signals = Signals::new(&self.jobs)?;
        let mut changes = None;
        loop {
            if !self.jobs.is_on() {
                return Ok(());
            }
            let folder = load_folder(&self.store()?)?.ok_or("not installed")?.path;
            // Listens before it looks, so a file that arrives meanwhile is not missed. If the
            // folder is gone for a while, it tries again.
            changes = match changes {
                Some(changes) => Changes::listen(&changes).map(|()| changes).ok(),
                None => Changes::new(&folder).ok(),
            };
            let next = self.look().and_then(|()| {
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
                Ok(None) if changes.is_some() => None,
                Ok(None) => Some(minute),
                Err(error) => {
                    self.log(&error.to_string());
                    Some(minute)
                }
            };
            if signals.wait(changes.as_ref(), time) == Woken::Stop {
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

    fn look(&self) -> Result<()> {
        let mut asked = HashSet::new();
        // Not locked while it waits for a download to finish, so the window keeps working.
        while self.look_once(&mut asked)? {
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
        let (disk, installed_at) = self.disk(&store)?.ok_or("not installed")?;
        disk.recover()?;
        #[cfg(debug_assertions)]
        if self.jobs.data.join("answers").exists() {
            let ask = &crate::disk::Scripted(self.jobs.data.clone());
            return run_engine(&mut store, &disk, ask, installed_at, asked);
        }
        run_engine(&mut store, &disk, &Popup, installed_at, asked)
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
            folder: None,
            watching: self.is_watching(&store)?,
            ask_new: ask_new(&store)?,
            remind: is_true(store.setting("remind")?),
        };
        if let Some((disk, installed_at)) = self.disk(&store)? {
            // While a run is active, this is its job.
            if let Some(_only_one) = self.try_lock("run")? {
                disk.recover()?;
                store.reconcile(&SystemClock)?;
            }
            window.folder = disk
                .folder
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into());
            let snapshot = desk(&mut store, &disk, installed_at).snapshot();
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
        let (disk, installed_at) = self.disk(&store)?.ok_or("not installed")?;
        let outcome = desk(&mut store, &disk, installed_at).act(action, ids, until)?;
        if let Some(path) = &outcome.locked_in_trash {
            system::reveal(path)?;
        }
        self.refresh_timer(&store)?;
        Ok(outcome)
    }

    pub fn undo(&self, before: &[Before]) -> Result<Outcome> {
        let mut store = self.store()?;
        let (disk, installed_at) = self.disk(&store)?.ok_or("not installed")?;
        let outcome = desk(&mut store, &disk, installed_at).undo(before)?;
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

    fn disk(&self, store: &Store) -> Result<Option<(SystemDisk, DateTime<Utc>)>> {
        let (Some(folder), Some(at)) = (load_folder(store)?, store.setting("installed_at")?) else {
            return Ok(None);
        };
        let disk = SystemDisk {
            folder,
            staging: self.jobs.data.join("staging"),
        };
        Ok(Some((disk, DateTime::parse_from_rfc3339(&at)?.to_utc())))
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

    /// Fails while a run is active, which may be waiting for an answer.
    fn no_run(&self) -> Result<File> {
        let lock = self.try_lock("run")?;
        Ok(lock.ok_or("Lapse is asking about another file. Answer that first.")?)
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
    installed_at: DateTime<Utc>,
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
        installed_at,
        ask_new,
        remind,
        demo,
    };
    Ok(engine.run(asked)?)
}

fn desk<'a>(
    store: &'a mut Store,
    disk: &'a SystemDisk,
    installed_at: DateTime<Utc>,
) -> Desk<'a, SystemClock, SystemDisk> {
    Desk {
        store,
        clock: &SystemClock,
        disk,
        installed_at,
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

/// A whole home folder, or anything outside it, is too broad to watch.
fn is_allowed(folder: &Path, home: &Path) -> bool {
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
        let folder = ApprovedDir::approve(&app.downloads()).unwrap();
        let mut store = app.store().unwrap();
        save_folder(&mut store, &folder).unwrap();
        store
            .set_setting("installed_at", &Utc::now().to_rfc3339())
            .unwrap();
        (app, folder.path)
    }

    #[test]
    fn a_file_that_never_stops_changing_does_not_lock_the_window_out() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::time::Instant;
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
            let run = scope.spawn(|| app.look().map_err(|e| e.to_string()));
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
}
