//! Windows side: starts Lapse at sign-in, and lets it sleep until a file or a deadline comes.
//! Windows has no trigger for "a folder changed" like launchd, so one small program has to wait.

use chrono::{DateTime, Utc};
use std::ffi::c_void;
use std::io;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::core::{HSTRING, w};

pub const NO_ACCESS: &str = "Windows does not let Lapse open this folder.";
pub const MOVE_FIRST: &str = "Extract the whole zip to a folder that you keep, then open Lapse \
    from there.";
const RUN_KEY: windows::core::PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");

/// Shows a file in File Explorer.
pub fn reveal(path: &Path) -> io::Result<()> {
    // Explorer wants the quotes after the comma. A path cannot contain quotes.
    let select = format!("/select,\"{}\"", path.display());
    Command::new("explorer.exe").raw_arg(select).spawn()?;
    Ok(())
}

/// The program that waits in the background, and how to reach it.
pub struct Jobs {
    pub label: String,
    pub data: PathBuf,
}

impl Jobs {
    pub fn locate(home: &Path, test_home: Option<&Path>) -> Self {
        match test_home {
            Some(dir) => Self {
                label: "dev.lapse.test".into(),
                data: dir.into(),
            },
            None => Self {
                label: "dev.lapse.agent".into(),
                data: std::env::var_os("LOCALAPPDATA")
                    .map_or_else(|| home.join(r"AppData\Local"), PathBuf::from)
                    .join("Lapse"),
            },
        }
    }

    /// Whether Windows starts Lapse at sign-in.
    pub fn is_on(&self) -> bool {
        // SAFETY: both names are NUL-terminated and no value is read.
        unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                &HSTRING::from(&self.label),
                RRF_RT_REG_SZ,
                None,
                None,
                None,
            )
        }
        .is_ok()
    }

    /// Starts Lapse at sign-in, and right now. It finds the folders in its own data.
    pub fn install(&self, program: &[&str], _folders: &[&Path]) -> io::Result<()> {
        let [path, args @ ..] = program else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        let line: Vec<String> = program.iter().map(|part| format!("\"{part}\"")).collect();
        let line = HSTRING::from(line.join(" "));
        // SAFETY: the value is a NUL-terminated string, and its size counts the NUL.
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                &HSTRING::from(&self.label),
                REG_SZ.0,
                Some(line.as_ptr().cast::<c_void>()),
                (line.len() as u32 + 1) * 2,
            )
        }
        .ok()?;
        Command::new(path)
            .args(args)
            .current_dir(&self.data)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(DETACHED_PROCESS.0)
            .spawn()?;
        Ok(())
    }

    /// The waiting program reads the deadlines itself, so it only has to look again.
    pub fn wake_at(&self, _: Option<DateTime<Utc>>) -> io::Result<()> {
        self.signal("wake");
        Ok(())
    }

    pub fn uninstall(&self) -> io::Result<()> {
        // SAFETY: both names are NUL-terminated.
        let result =
            unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, &HSTRING::from(&self.label)) };
        if self.is_on() {
            result.ok()?;
        }
        self.signal("stop");
        Ok(())
    }

    fn event_name(&self, name: &str) -> HSTRING {
        HSTRING::from(format!(r"Local\{}.{name}", self.label))
    }

    fn signal(&self, name: &str) {
        // Fails when no program is waiting, which is fine.
        // SAFETY: the name is NUL-terminated, and the handle is closed once.
        unsafe {
            if let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, &self.event_name(name)) {
                let _ = SetEvent(event);
                let _ = CloseHandle(event);
            }
        }
    }
}

/// What the waiting program waits for.
pub struct Signals {
    stop: HANDLE,
    wake: HANDLE,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Woken {
    Stop,
    Look,
}

impl Signals {
    pub fn new(jobs: &Jobs) -> io::Result<Self> {
        // SAFETY: the names are NUL-terminated; `drop` closes the handles.
        let event = |name| unsafe { CreateEventW(None, false, false, &jobs.event_name(name)) };
        Ok(Self {
            stop: event("stop")?,
            wake: event("wake")?,
        })
    }

    /// Waits for a signal, a change in a folder, or the end of `time`. Uses no processor time.
    pub fn wait<'a>(
        &self,
        folders: impl IntoIterator<Item = &'a Changes>,
        time: Option<Duration>,
    ) -> Woken {
        let mut handles = vec![self.stop, self.wake];
        handles.extend(folders.into_iter().map(|changes| changes.0));
        let time = time.map_or(INFINITE, |time| {
            // Rounded up. Windows can still wake up to one clock tick early, so callers check the time.
            u32::try_from(time.as_millis() + 1).unwrap_or(INFINITE - 1)
        });
        // SAFETY: all handles are open.
        let woken = unsafe { WaitForMultipleObjects(&handles, false, time) };
        if woken == WAIT_OBJECT_0 {
            return Woken::Stop;
        }
        Woken::Look
    }
}

impl Drop for Signals {
    fn drop(&mut self) {
        // SAFETY: both handles are open and owned by this value.
        unsafe {
            let _ = CloseHandle(self.stop);
            let _ = CloseHandle(self.wake);
        }
    }
}

/// Notices new, renamed and written files directly inside a folder. Changes that happen between
/// two waits are kept.
pub struct Changes(HANDLE);

impl Changes {
    pub fn new(folder: &Path) -> io::Result<Self> {
        let kinds =
            FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE;
        // SAFETY: the path is NUL-terminated; `drop` closes the handle.
        let handle = unsafe { FindFirstChangeNotificationW(&HSTRING::from(folder), false, kinds) }?;
        Ok(Self(handle))
    }

    /// Starts listening again. Call before looking at the folder, so nothing is missed.
    pub fn listen(&self) -> io::Result<()> {
        // SAFETY: the handle is open.
        Ok(unsafe { FindNextChangeNotification(self.0) }?)
    }
}

impl Drop for Changes {
    fn drop(&mut self) {
        // SAFETY: the handle is open and owned by this value.
        let _ = unsafe { FindCloseChangeNotification(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn jobs(label: &str) -> Jobs {
        Jobs {
            label: label.into(),
            data: PathBuf::new(),
        }
    }

    #[test]
    fn waiting_ends_for_a_signal_or_the_time() {
        let jobs = jobs("dev.lapse.test.signals");
        let signals = Signals::new(&jobs).unwrap();
        let start = Instant::now();
        let time = Duration::from_millis(80);
        assert_eq!(signals.wait([], Some(time)), Woken::Look);
        // Windows counts waits in clock ticks of up to 15.6 ms, so one can end that much early.
        assert!(start.elapsed() >= time - Duration::from_millis(16));
        jobs.wake_at(None).unwrap();
        assert_eq!(signals.wait([], None), Woken::Look);
        jobs.signal("stop");
        assert_eq!(signals.wait([], None), Woken::Stop);
    }

    #[test]
    fn change_between_two_waits_is_kept() {
        let temp = tempfile::tempdir().unwrap();
        let signals = Signals::new(&jobs("dev.lapse.test.changes")).unwrap();
        let changes = Changes::new(temp.path()).unwrap();
        for name in ["a", "b"] {
            std::fs::write(temp.path().join(name), "x").unwrap();
            let start = Instant::now();
            let long = Duration::from_secs(20);
            assert_eq!(signals.wait([&changes], Some(long)), Woken::Look);
            assert!(start.elapsed() < long);
            changes.listen().unwrap();
        }
    }

    #[test]
    fn a_change_in_any_folder_ends_the_wait() {
        let temps = [(); 3].map(|()| tempfile::tempdir().unwrap());
        let signals = Signals::new(&jobs("dev.lapse.test.folders")).unwrap();
        let changes: Vec<_> = temps
            .iter()
            .map(|temp| Changes::new(temp.path()).unwrap())
            .collect();
        for (temp, change) in temps.iter().zip(&changes) {
            std::fs::write(temp.path().join("a"), "x").unwrap();
            let start = Instant::now();
            let long = Duration::from_secs(20);
            assert_eq!(signals.wait(&changes, Some(long)), Woken::Look);
            assert!(start.elapsed() < long);
            // Creating and writing a file can report more than one change.
            std::thread::sleep(Duration::from_millis(100));
            change.listen().unwrap();
            while signals.wait([change], Some(Duration::from_millis(100))) == Woken::Look
                && start.elapsed() < Duration::from_secs(1)
            {
                change.listen().unwrap();
            }
        }
    }
}
