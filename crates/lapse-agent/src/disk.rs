//! The real files and the real popup. The platform and popup crates hide what differs by system.

use crate::engine::{Ask, Disk, Found, Question, Scan};
use lapse_platform::{
    ApprovedDir, Comparison, FileIdentity, ObjectId, Reason, Rejection, Removal, added_at,
    identify, is_being_written, is_in_use, move_exclusive, move_to_trash,
};
use lapse_popup::{Answer, Prompt};
use lapse_storage::{Error, FileCheck, FileInfo, Store, TrashError};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use std::{fs, io};

const NANOS: i64 = 1_000_000_000;

pub struct SystemDisk {
    pub folder: ApprovedDir,
    /// Files pass through here on their way to Trash.
    pub staging: PathBuf,
}

impl SystemDisk {
    /// Puts back files that a crash left half way.
    pub fn recover(&self) -> io::Result<()> {
        fs::create_dir_all(&self.staging)?;
        for operation in fs::read_dir(&self.staging)? {
            let operation = operation?.path();
            // Finder may leave a file of its own here. That must not stop Lapse.
            let Ok(files) = fs::read_dir(&operation) else {
                continue;
            };
            for file in files {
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

impl Disk for SystemDisk {
    fn scan(&self) -> io::Result<Scan> {
        let mut scan = Scan::default();
        for entry in fs::read_dir(&self.folder.path)? {
            let path = entry?.path();
            if is_unfinished(&path) {
                continue;
            }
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
            if settled && !is_being_written(&path) {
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
                Comparison::Same if is_in_use(&info.path) => FileCheck::Busy,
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
}

/// Browsers download under another name and rename the file at the end, which starts Lapse again.
fn is_unfinished(path: &Path) -> bool {
    const ENDINGS: [&str; 5] = ["crdownload", "part", "partial", "opdownload", "download"];
    let ending = path.extension().and_then(|e| e.to_str());
    ending.is_some_and(|e| ENDINGS.iter().any(|known| e.eq_ignore_ascii_case(known)))
        // Firefox holds the final name with an empty file.
        || path.file_name().is_some_and(|name| {
            let mut part = name.to_owned();
            part.push(".part");
            path.with_file_name(part).exists()
        })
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
            chrono::Local::now().format("%T"),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unfinished_downloads_wait() {
        let temp = tempfile::tempdir().unwrap();
        let file = |name: &str| {
            fs::write(temp.path().join(name), "").unwrap();
            temp.path().join(name)
        };
        assert!(is_unfinished(&file("Unconfirmed 1.crdownload")));
        let firefox = file("movie.mp4");
        assert!(!is_unfinished(&firefox));
        file("movie.mp4.part");
        assert!(is_unfinished(&firefox));
        assert!(!is_unfinished(&file("part")));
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
    fn a_stray_file_in_staging_does_not_stop_lapse() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let folder = base.join("folder");
        fs::create_dir(&folder).unwrap();
        let disk = SystemDisk {
            folder: ApprovedDir::approve(&folder).unwrap(),
            staging: base.join("staging"),
        };
        fs::create_dir_all(disk.staging.join("one")).unwrap();
        fs::write(disk.staging.join("one").join("a.txt"), "mine").unwrap();
        // Finder leaves this in every folder that someone opens.
        fs::write(disk.staging.join(".DS_Store"), "").unwrap();
        disk.recover().unwrap();
        assert!(folder.join("a.txt").exists());
    }

    #[test]
    fn crash_leftovers_go_back_without_replacing_anything() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let folder = base.join("folder");
        fs::create_dir(&folder).unwrap();
        let disk = SystemDisk {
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
