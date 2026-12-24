//! macOS side: launchd starts Lapse, the platform crate handles files, AppKit asks.

use crate::engine::{Ask, Disk, Found, Question, Scan};
use chrono::{DateTime, Datelike, Local, TimeDelta, Timelike, Utc};
use lapse_platform::{
    ApprovedDir, Comparison, FileIdentity, ObjectId, Reason, Rejection, Removal, added_at,
    identify, move_exclusive, move_to_trash,
};
use lapse_popup::{Answer, Prompt};
use lapse_storage::{Error, FileCheck, FileInfo, Store, TrashError};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};
use std::{fs, io};

const NANOS: i64 = 1_000_000_000;

pub struct MacDisk {
    pub folder: ApprovedDir,
    /// Files pass through here on their way to Trash.
    pub staging: PathBuf,
}

impl MacDisk {
    /// Puts back files that a crash left half way.
    pub fn recover(&self) -> io::Result<()> {
        fs::create_dir_all(&self.staging)?;
        for operation in fs::read_dir(&self.staging)? {
            let operation = operation?.path();
            for file in fs::read_dir(&operation)? {
                let file = file?;
                // If the name is taken, the file stays here and is tried again next time.
                let _ = move_exclusive(&file.path(), &self.folder.path.join(file.file_name()));
            }
            // Fails unless empty.
            let _ = fs::remove_dir(&operation);
        }
        Ok(())
    }
}

impl Disk for MacDisk {
    fn scan(&self) -> io::Result<Scan> {
        let mut scan = Scan::default();
        for entry in fs::read_dir(&self.folder.path)? {
            let path = entry?.path();
            // Not eligible, unreadable, or gone again: leave it alone.
            let (Ok(file), Ok(added)) = (identify(&path, &self.folder), added_at(&path)) else {
                continue;
            };
            let modified = fs::metadata(&path).and_then(|m| m.modified());
            let settled = modified.is_ok_and(|at| {
                let age = SystemTime::now().duration_since(at);
                // A date in the future says nothing about whether the file is finished.
                age.map_or(true, |age| age > Duration::from_secs(2))
            });
            if settled {
                scan.files.push(Found {
                    info: to_info(path, &file),
                    added_at: added.into(),
                });
            } else {
                scan.busy = true;
            }
        }
        Ok(scan)
    }

    fn check(&self, info: &FileInfo) -> FileCheck {
        let Some(expected) = to_identity(info) else {
            return FileCheck::Changed;
        };
        match identify(&info.path, &self.folder) {
            Ok(now) => match expected.compare(&now) {
                Comparison::Same => FileCheck::Verified,
                Comparison::ContentChanged => FileCheck::Changed,
                Comparison::DifferentFile => FileCheck::Missing,
            },
            Err(Rejection::Io(e)) if e.kind() == io::ErrorKind::NotFound => {
                // An unreachable folder does not mean the file is gone.
                if self.folder.path.is_dir() {
                    FileCheck::Missing
                } else {
                    FileCheck::NoAccess
                }
            }
            Err(Rejection::Io(_) | Rejection::ApprovedDirChanged) => FileCheck::NoAccess,
            Err(_) => FileCheck::Changed,
        }
    }

    fn trash(&self, info: &FileInfo, operation: &str) -> Result<Option<PathBuf>, TrashError> {
        let expected = to_identity(info).ok_or(TrashError::NotMoved("bad_identity"))?;
        let staging = self.staging.join(operation);
        match move_to_trash(&info.path, &self.folder, &expected, &staging) {
            Removal::Trashed { location } => Ok(Some(location)),
            Removal::NotRemoved(Reason::TrashFailed(_)) => {
                Err(TrashError::NotMoved("trash_refused"))
            }
            Removal::NotRemoved(Reason::Io(_)) => Err(TrashError::NotMoved("io")),
            // The file changed in the last moment, so ask instead of giving up on it.
            Removal::NotRemoved(_) => Err(uncertain("changed", None)),
            Removal::Stranded { location, .. } => Err(uncertain("stranded", Some(location))),
            Removal::WrongItem { location } => Err(uncertain("wrong_item", Some(location))),
            Removal::Unverified { location, .. } => Err(uncertain("unverified", Some(location))),
        }
    }

    fn put_back(&self, from: &Path, to: &Path) -> io::Result<()> {
        move_exclusive(from, to)
    }

    fn wait(&self, time: Duration) {
        std::thread::sleep(time);
    }
}

fn uncertain(reason: &'static str, location: Option<PathBuf>) -> TrashError {
    TrashError::Uncertain { reason, location }
}

fn to_info(path: PathBuf, file: &FileIdentity) -> FileInfo {
    FileInfo {
        path,
        platform_reference: vec![],
        volume_id: file.id.volume_uuid.clone().into_bytes(),
        resource_id: id_text(&file.id).into_bytes(),
        size_bytes: file.size,
        modified_at_ns: file.modified.0 * NANOS + file.modified.1,
    }
}

fn to_identity(info: &FileInfo) -> Option<FileIdentity> {
    let volume = String::from_utf8(info.volume_id.clone()).ok()?;
    Some(FileIdentity {
        id: parse_id(volume, std::str::from_utf8(&info.resource_id).ok()?)?,
        size: info.size_bytes,
        modified: (
            info.modified_at_ns.div_euclid(NANOS),
            info.modified_at_ns.rem_euclid(NANOS),
        ),
    })
}

fn id_text(id: &ObjectId) -> String {
    format!("{} {} {}", id.inode, id.created.0, id.created.1)
}

fn parse_id(volume_uuid: String, text: &str) -> Option<ObjectId> {
    let mut parts = text.split(' ');
    let id = ObjectId {
        volume_uuid,
        inode: parts.next()?.parse().ok()?,
        created: (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?),
    };
    parts.next().is_none().then_some(id)
}

/// Test builds only: answers from a file instead of showing a popup, and logs each question.
#[cfg(debug_assertions)]
pub struct Scripted(pub PathBuf);

#[cfg(debug_assertions)]
impl Ask for Scripted {
    fn ask(&self, question: &Question) -> Option<usize> {
        use io::Write;
        let answers = fs::read_to_string(self.0.join("answers")).ok()?;
        let mut log = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.0.join("asked"))
            .ok()?;
        let detail = question.detail.replace('\n', " / ");
        writeln!(
            log,
            "{} {} | {detail}",
            Local::now().format("%T"),
            question.title
        )
        .ok()?;
        let wanted = |choice: &&str| answers.lines().any(|line| line == *choice);
        question.choices.iter().position(wanted)
    }
}

pub struct Popup;

impl Ask for Popup {
    fn ask(&self, question: &Question) -> Option<usize> {
        let answer = lapse_popup::ask(&Prompt {
            title: question.title,
            detail: question.detail,
            file: Some(question.file),
            choices: question.choices,
            escape: question.escape,
            timeout: Duration::from_secs(120),
        });
        match answer {
            Answer::Choice(choice) => Some(choice),
            Answer::TimedOut => None,
        }
    }
}

pub fn save_folder(store: &mut Store, folder: &ApprovedDir) -> Result<(), Error> {
    let path = folder.path.to_str().ok_or(Error::NonUtf8Path)?;
    store.set_setting("folder.path", path)?;
    store.set_setting("folder.volume", &folder.id.volume_uuid)?;
    store.set_setting("folder.id", &id_text(&folder.id))
}

pub fn load_folder(store: &Store) -> Result<Option<ApprovedDir>, Error> {
    let get = |key| store.setting(key);
    let (Some(path), Some(volume), Some(id)) = (
        get("folder.path")?,
        get("folder.volume")?,
        get("folder.id")?,
    ) else {
        return Ok(None);
    };
    Ok(parse_id(volume, &id).map(|id| ApprovedDir {
        path: path.into(),
        id,
    }))
}

/// The launchd jobs. One starts Lapse, the other only touches a file that the first one watches,
/// so Lapse can change its own next start without stopping itself.
pub struct Jobs {
    pub label: String,
    /// Where the job files live.
    pub agents: PathBuf,
    pub data: PathBuf,
}

impl Jobs {
    fn plist(&self, label: &str) -> PathBuf {
        self.agents.join(format!("{label}.plist"))
    }

    fn timer(&self) -> String {
        format!("{}.timer", self.label)
    }

    /// Whether macOS starts Lapse for new files.
    pub fn is_on(&self) -> bool {
        self.plist(&self.label).exists()
    }

    fn wake_file(&self) -> PathBuf {
        self.data.join("wake")
    }

    /// Starts Lapse whenever `folder` changes, at login, and right now.
    pub fn install(&self, program: &[&str], folder: &Path) -> io::Result<()> {
        fs::create_dir_all(&self.agents)?;
        fs::write(self.wake_file(), "")?;
        let log = self.data.join("lapse.log");
        let body = format!(
            "<key>ProgramArguments</key>{}\
             <key>WatchPaths</key>{}\
             <key>RunAtLoad</key><true/>\
             <key>ThrottleInterval</key><integer>2</integer>\
             <key>ProcessType</key><string>Interactive</string>\
             <key>StandardErrorPath</key><string>{}</string>",
            array(program),
            array(&[text(folder)?, text(&self.wake_file())?]),
            escape(text(&log)?),
        );
        self.load(&self.label, &body)
    }

    /// Replaces the next timed start. `None` clears it.
    pub fn wake_at(&self, at: Option<DateTime<Utc>>) -> io::Result<()> {
        let label = self.timer();
        let Some(at) = at else {
            return self.unload(&label);
        };
        let at = next_minute(at, Utc::now()).with_timezone(&Local);
        let body = format!(
            "<key>ProgramArguments</key>{}\
             <key>StartCalendarInterval</key><dict>\
             <key>Month</key><integer>{}</integer>\
             <key>Day</key><integer>{}</integer>\
             <key>Hour</key><integer>{}</integer>\
             <key>Minute</key><integer>{}</integer></dict>",
            array(&["/usr/bin/touch", text(&self.wake_file())?]),
            at.month(),
            at.day(),
            at.hour(),
            at.minute(),
        );
        self.load(&label, &body)
    }

    pub fn uninstall(&self) -> io::Result<()> {
        self.unload(&self.timer())?;
        self.unload(&self.label)
    }

    fn load(&self, label: &str, body: &str) -> io::Result<()> {
        self.unload(label)?;
        let path = self.plist(label);
        fs::write(
            &path,
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                 <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
                 \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
                 <plist version=\"1.0\"><dict><key>Label</key><string>{}</string>{body}</dict></plist>\n",
                escape(label)
            ),
        )?;
        let output = Command::new("/bin/launchctl")
            .args(["bootstrap", &domain()?, text(&path)?])
            .output()?;
        if output.status.success() {
            return Ok(());
        }
        let message = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(io::Error::other(format!("launchctl: {message}")))
    }

    fn unload(&self, label: &str) -> io::Result<()> {
        // Fails when the job is not loaded, which is fine.
        Command::new("/bin/launchctl")
            .args(["bootout", &format!("{}/{label}", domain()?)])
            .output()?;
        match fs::remove_file(self.plist(label)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

/// launchd works in whole minutes. Rounds up, and never returns a minute that already began.
fn next_minute(at: DateTime<Utc>, now: DateTime<Utc>) -> DateTime<Utc> {
    let at = at.max(now + TimeDelta::seconds(1));
    let whole = at.timestamp() + i64::from(at.timestamp_subsec_nanos() > 0);
    DateTime::from_timestamp((whole + 59).div_euclid(60) * 60, 0).unwrap_or(at)
}

/// The launchd domain of the signed-in user.
fn domain() -> io::Result<String> {
    use std::os::unix::fs::MetadataExt;
    let home = std::env::home_dir().ok_or(io::ErrorKind::NotFound)?;
    Ok(format!("gui/{}", fs::metadata(home)?.uid()))
}

fn text(path: &Path) -> io::Result<&str> {
    path.to_str()
        .ok_or_else(|| io::Error::other("path is not valid UTF-8"))
}

fn array(items: &[&str]) -> String {
    let items: String = items
        .iter()
        .map(|item| format!("<string>{}</string>", escape(item)))
        .collect();
    format!("<array>{items}</array>")
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(time: &str) -> DateTime<Utc> {
        time.parse().unwrap()
    }

    #[test]
    fn timed_start_rounds_up_to_a_minute_that_is_still_ahead() {
        let now = at("2026-12-24T10:00:30Z");
        for (wanted, start) in [
            ("2026-12-24T10:05:00Z", "2026-12-24T10:05:00Z"),
            ("2026-12-24T10:05:00.5Z", "2026-12-24T10:06:00Z"),
            ("2026-12-24T10:05:01Z", "2026-12-24T10:06:00Z"),
            ("2026-12-24T09:00:00Z", "2026-12-24T10:01:00Z"),
        ] {
            assert_eq!(next_minute(at(wanted), now), at(start), "{wanted}");
        }
    }

    #[test]
    fn identity_survives_storage() {
        let file = FileIdentity {
            id: ObjectId {
                volume_uuid: "AB-12".into(),
                inode: 42,
                created: (1_700_000_000, 5),
            },
            size: 7,
            // Before 1970, with a fraction.
            modified: (-3, 250),
        };
        assert_eq!(to_identity(&to_info("/a".into(), &file)), Some(file));
    }

    #[test]
    fn crash_leftovers_go_back_without_replacing_anything() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let folder = base.join("folder");
        fs::create_dir(&folder).unwrap();
        let disk = MacDisk {
            folder: ApprovedDir::approve(&folder).unwrap(),
            staging: base.join("staging"),
        };
        for (operation, name) in [("one", "free.txt"), ("two", "taken.txt")] {
            fs::create_dir_all(disk.staging.join(operation)).unwrap();
            fs::write(disk.staging.join(operation).join(name), "mine").unwrap();
        }
        fs::write(folder.join("taken.txt"), "other").unwrap();

        disk.recover().unwrap();
        assert_eq!(fs::read_to_string(folder.join("free.txt")).unwrap(), "mine");
        assert_eq!(
            fs::read_to_string(folder.join("taken.txt")).unwrap(),
            "other"
        );
        assert!(!disk.staging.join("one").exists());
        assert!(disk.staging.join("two/taken.txt").exists());
    }
}
