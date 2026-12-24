//! Lapse on this Mac: its data, its launchd jobs, and what the two programs do with them.

use crate::desk::{Action, Before, Desk, Outcome, Snapshot};
use crate::engine::{Ask, Engine, next_run};
use crate::macos::{Jobs, MacDisk, Popup, load_folder, save_folder};
use chrono::{DateTime, Utc};
use lapse_core::clock::{Clock, SystemClock};
use lapse_platform::ApprovedDir;
use lapse_storage::Store;
use serde::Serialize;
use std::error::Error;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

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
        let home = std::env::home_dir()
            .ok_or("no home folder")?
            .canonicalize()?;
        let test_home = test_home.map(Path::canonicalize).transpose()?;
        let jobs = match &test_home {
            Some(dir) => Jobs {
                label: "dev.lapse.test".into(),
                agents: dir.join("agents"),
                data: dir.clone(),
            },
            None => Jobs {
                label: "dev.lapse.agent".into(),
                agents: home.join("Library/LaunchAgents"),
                data: home.join("Library/Application Support/Lapse"),
            },
        };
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
            None => self.home.join("Downloads"),
        }
    }

    /// Asks about files added to `folder` from now on. `program` is what macOS starts.
    /// Without `demo`, the earlier choice stays.
    pub fn turn_on(&self, program: &Path, folder: &Path, demo: Option<bool>) -> Result<()> {
        let folder = folder.canonicalize()?;
        if !is_allowed(&folder, &self.home) {
            return Err("choose a folder inside your home folder, such as Downloads".into());
        }
        let approved =
            ApprovedDir::approve(&folder).map_err(|e| format!("cannot use it: {e:?}"))?;
        let program = program.canonicalize()?;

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

        let mut command = vec![utf8(&program)?, "run"];
        if let Some(dir) = &self.test_home {
            command.extend(["--home", utf8(dir)?]);
        }
        self.jobs.uninstall()?;
        self.jobs.install(&command, &approved.path)?;
        self.refresh_timer(&store)
    }

    /// No questions and no removals until it is turned on again. Files and choices stay.
    pub fn turn_off(&self) -> Result<()> {
        let _no_run = self.no_run()?;
        Ok(self.jobs.uninstall()?)
    }

    /// One start by macOS: look, ask, act, set the next start, stop.
    pub fn run(&self) -> Result<()> {
        let _only_one = self.lock("run")?;
        let mut store = self.store()?;
        let (disk, installed_at) = self.disk(&store)?.ok_or("not installed")?;
        disk.recover()?;
        #[cfg(debug_assertions)]
        if self.jobs.data.join("answers").exists() {
            let ask = &crate::macos::Scripted(self.jobs.data.clone());
            run_engine(&mut store, &disk, ask, installed_at)?;
            return self.refresh_timer(&store);
        }
        run_engine(&mut store, &disk, &Popup, installed_at)?;
        self.refresh_timer(&store)
    }

    pub fn window(&self) -> Result<Window> {
        let mut store = self.store()?;
        let mut window = Window {
            snapshot: Snapshot {
                files: vec![],
                history: vec![],
                paused: store.paused()?,
            },
            folder: None,
            watching: self.jobs.is_on(),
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
                    "macOS does not let Lapse see this folder. Allow it in System Settings, \
                     under Privacy & Security, Files & Folders."
                        .into()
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
            Command::new("/usr/bin/open").arg("-R").arg(path).status()?;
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

    fn disk(&self, store: &Store) -> Result<Option<(MacDisk, DateTime<Utc>)>> {
        let (Some(folder), Some(at)) = (load_folder(store)?, store.setting("installed_at")?) else {
            return Ok(None);
        };
        let disk = MacDisk {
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
    disk: &MacDisk,
    ask: &impl Ask,
    installed_at: DateTime<Utc>,
) -> Result<()> {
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
    engine.run()?;
    Ok(())
}

fn desk<'a>(
    store: &'a mut Store,
    disk: &'a MacDisk,
    installed_at: DateTime<Utc>,
) -> Desk<'a, SystemClock, MacDisk> {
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

/// A whole home folder, or anything outside it, is too broad to watch.
fn is_allowed(folder: &Path, home: &Path) -> bool {
    folder != home && folder.starts_with(home) && !folder.starts_with(home.join("Library"))
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
