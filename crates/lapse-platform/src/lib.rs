//! File identity, scope checks and recoverable removal, with the same functions on macOS and
//! Windows. Empty elsewhere.
#![cfg(any(target_os = "macos", windows))]

use std::io;
use std::path::PathBuf;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

/// Identifies one file or directory across renames and restarts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectId {
    pub volume_uuid: String,
    /// The file number on its volume. Windows needs up to 128 bits.
    pub inode: u128,
    /// Seconds and nanoseconds. Guards against a reused inode.
    pub created: (i64, i64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileIdentity {
    pub id: ObjectId,
    pub size: u64,
    pub modified: (i64, i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comparison {
    Same,
    ContentChanged,
    DifferentFile,
}

impl FileIdentity {
    pub fn compare(&self, now: &FileIdentity) -> Comparison {
        if self.id != now.id {
            Comparison::DifferentFile
        } else if self != now {
            Comparison::ContentChanged
        } else {
            Comparison::Same
        }
    }
}

/// A directory the user approved. Both fields must still match on every operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovedDir {
    pub path: PathBuf,
    pub id: ObjectId,
}

/// Why a path cannot be tracked or removed.
#[derive(Debug)]
pub enum Rejection {
    OutsideApprovedDir,
    /// The approved path now leads to another directory.
    ApprovedDirChanged,
    Symlink,
    NotRegularFile,
    HardLinked,
    Hidden,
    /// The path is inside a package, such as an app bundle.
    Package,
    Alias,
    CloudManaged,
    InTrash,
    /// Not a local, non-removable volume of a kind that has a dependable Trash.
    UnsupportedVolume,
    Io(io::Error),
}

impl From<io::Error> for Rejection {
    fn from(error: io::Error) -> Self {
        match error.raw_os_error() {
            #[cfg(target_os = "macos")]
            Some(libc::ELOOP) => Self::Symlink,
            _ => Self::Io(error),
        }
    }
}

#[derive(Debug)]
pub enum Reason {
    Rejected(Rejection),
    ContentChanged,
    DifferentFile,
    Io(io::Error),
    /// The system refused to move the file to Trash.
    TrashFailed(String),
}

#[must_use]
#[derive(Debug)]
pub enum Removal {
    Trashed {
        location: PathBuf,
    },
    /// The file is at its original path.
    NotRemoved(Reason),
    /// An item was taken out of its folder and could not be put back. Nothing was deleted.
    Stranded {
        location: PathBuf,
        reason: Reason,
    },
    /// Something other than the tracked file is in Trash at `location`.
    WrongItem {
        location: PathBuf,
    },
    /// The system reported success, but the item in Trash could not be checked.
    Unverified {
        location: PathBuf,
        error: io::Error,
    },
}

fn mismatch(expected: &FileIdentity, now: &FileIdentity) -> Option<Reason> {
    match expected.compare(now) {
        Comparison::Same => None,
        Comparison::ContentChanged => Some(Reason::ContentChanged),
        Comparison::DifferentFile => Some(Reason::DifferentFile),
    }
}
