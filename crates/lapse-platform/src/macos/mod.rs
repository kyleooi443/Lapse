use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{
    NSDate, NSFileManager, NSNumber, NSString, NSURL, NSURLAddedToDirectoryDateKey,
    NSURLIsAliasFileKey, NSURLIsHiddenKey, NSURLIsPackageKey, NSURLIsUbiquitousItemKey,
    NSURLResourceKey, NSURLVolumeIsEjectableKey, NSURLVolumeIsInternalKey,
    NSURLVolumeIsRemovableKey, NSURLVolumeUUIDStringKey,
};
use std::ffi::{CStr, CString, OsStr};
use std::fs::{self, DirBuilder, File, Metadata, OpenOptions};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::macos::fs::MetadataExt as _;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt as _, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(test)]
mod tests;

// From <sys/stat.h> and <sys/stdio.h>; missing from the libc crate.
const SF_DATALESS: u32 = 0x4000_0000;
const RENAME_NOFOLLOW_ANY: libc::c_uint = 0x10;

/// Identifies one file or directory across renames and restarts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectId {
    pub volume_uuid: String,
    pub inode: u64,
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
    /// Not a local, internal, non-removable APFS volume.
    UnsupportedVolume,
    Io(io::Error),
}

impl From<io::Error> for Rejection {
    fn from(error: io::Error) -> Self {
        match error.raw_os_error() {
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

impl ApprovedDir {
    /// Resolves symlinks once, at approval, then records the real directory.
    pub fn approve(path: &Path) -> Result<Self, Rejection> {
        let path = path.canonicalize()?;
        check_location(&path)?;
        check_attributes(&path)?;
        let id = object_id(&open_dir(&path)?)?;
        Ok(Self { path, id })
    }
}

/// Checks that `path` is eligible and returns its identity.
pub fn identify(path: &Path, approved: &ApprovedDir) -> Result<FileIdentity, Rejection> {
    check(path, approved).map(|candidate| candidate.identity)
}

/// Moves the file to Trash only if it is still `expected`.
///
/// `staging` must not exist yet, must be on the same volume and must contain no symlinks.
/// Record it before calling: after a crash, the file may be inside it.
pub fn move_to_trash(
    path: &Path,
    approved: &ApprovedDir,
    expected: &FileIdentity,
    staging: &Path,
) -> Removal {
    remove(path, approved, expected, staging, &mut |_| {})
}

/// When the file was created in or moved into its folder. Edits and renames do not change it.
pub fn added_at(path: &Path) -> io::Result<SystemTime> {
    // SAFETY: reading one of Foundation's constant string globals.
    let key = unsafe { NSURLAddedToDirectoryDateKey };
    let seconds = resource(path, key)?
        .and_then(|value| value.downcast::<NSDate>().ok())
        .map(|date| date.timeIntervalSince1970())
        .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
        .ok_or_else(|| io::Error::other("no added date"))?;
    Ok(UNIX_EPOCH + seconds)
}

/// Moves a file without ever replacing an existing item. Both paths must be on one volume.
pub fn move_exclusive(from: &Path, to: &Path) -> io::Result<()> {
    let split = |path: &Path| match (path.parent(), path.file_name()) {
        (Some(dir), Some(name)) => Ok((open_dir(dir)?, c_string(name)?)),
        _ => Err(io::Error::from(io::ErrorKind::InvalidInput)),
    };
    let ((from, old), (to, new)) = (split(from)?, split(to)?);
    rename_exclusive(&from, &old, &to, &new)
}

/// Points where tests interfere with a removal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Checked,
    Staged,
    Verified,
}

/// `trashItem` takes a path, so whatever sits there at that instant is trashed. Moving the
/// file into a private folder first means other programs can no longer change that path.
fn remove(
    path: &Path,
    approved: &ApprovedDir,
    expected: &FileIdentity,
    staging: &Path,
    at: &mut dyn FnMut(Step),
) -> Removal {
    let candidate = match check(path, approved) {
        Ok(candidate) => candidate,
        Err(rejection) => return Removal::NotRemoved(Reason::Rejected(rejection)),
    };
    if let Some(reason) = mismatch(expected, &candidate.identity) {
        return Removal::NotRemoved(reason);
    }
    at(Step::Checked);

    if let Err(error) = DirBuilder::new().mode(0o700).create(staging) {
        return Removal::NotRemoved(Reason::Io(error));
    }
    let removal = remove_through(&candidate, expected, staging, at);
    // Succeeds only when the folder is empty, so a stranded file stays.
    let _ = fs::remove_dir(staging);
    removal
}

fn remove_through(
    candidate: &Candidate,
    expected: &FileIdentity,
    staging: &Path,
    at: &mut dyn FnMut(Step),
) -> Removal {
    let Candidate {
        file, parent, name, ..
    } = candidate;
    let staged_path = staging.join(OsStr::from_bytes(name.as_bytes()));
    let moved = open_dir(staging).and_then(|dir| {
        rename_exclusive(parent, name, &dir, name)?;
        Ok(dir)
    });
    let staging_dir = match moved {
        Ok(dir) => dir,
        Err(error) => return Removal::NotRemoved(Reason::Io(error)),
    };
    let put_back = |reason| match rename_exclusive(&staging_dir, name, parent, name) {
        Ok(()) => Removal::NotRemoved(reason),
        Err(_) => Removal::Stranded {
            location: staged_path.clone(),
            reason,
        },
    };
    at(Step::Staged);

    // An error here means a symlink, socket or unreadable item took the file's place.
    let staged = open_at(&staging_dir, name, libc::O_NONBLOCK).and_then(|file| file.metadata());
    let problem = match staged {
        Ok(meta) => mismatch(expected, &identity(&meta, &expected.id.volume_uuid)),
        Err(_) => Some(Reason::DifferentFile),
    };
    if let Some(reason) = problem {
        return put_back(reason);
    }
    at(Step::Verified);

    let location = match trash_item(&staged_path) {
        Ok(location) => location,
        Err(message) => return put_back(Reason::TrashFailed(message)),
    };
    // `file` is still open, so its inode cannot have been reused.
    let same = file.metadata().and_then(|ours| {
        let trashed = fs::symlink_metadata(&location)?;
        Ok((ours.dev(), ours.ino()) == (trashed.dev(), trashed.ino()))
    });
    match same {
        Ok(true) => Removal::Trashed { location },
        Ok(false) => Removal::WrongItem { location },
        Err(error) => Removal::Unverified { location, error },
    }
}

fn mismatch(expected: &FileIdentity, now: &FileIdentity) -> Option<Reason> {
    match expected.compare(now) {
        Comparison::Same => None,
        Comparison::ContentChanged => Some(Reason::ContentChanged),
        Comparison::DifferentFile => Some(Reason::DifferentFile),
    }
}

struct Candidate {
    file: File,
    parent: File,
    name: CString,
    identity: FileIdentity,
}

fn check(path: &Path, approved: &ApprovedDir) -> Result<Candidate, Rejection> {
    let relative = path
        .strip_prefix(&approved.path)
        .map_err(|_| Rejection::OutsideApprovedDir)?;
    let (Some(name), Some(parent)) = (relative.file_name(), relative.parent()) else {
        return Err(Rejection::OutsideApprovedDir);
    };
    if !relative
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
    {
        return Err(Rejection::OutsideApprovedDir);
    }
    check_location(path)?;

    let root = open_dir(&approved.path)?;
    if object_id(&root)? != approved.id {
        return Err(Rejection::ApprovedDirChanged);
    }
    let name = c_string(name)?;
    let parent = open_at(
        &root,
        &c_string(Path::new(".").join(parent).as_os_str())?,
        libc::O_DIRECTORY,
    )?;
    // O_NONBLOCK keeps a named pipe from hanging the open.
    let file = open_at(&parent, &name, libc::O_NONBLOCK)?;

    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(Rejection::NotRegularFile);
    }
    if meta.nlink() != 1 {
        return Err(Rejection::HardLinked);
    }
    if meta.st_flags() & SF_DATALESS != 0 {
        return Err(Rejection::CloudManaged);
    }
    for part in path
        .ancestors()
        .take_while(|p| p.starts_with(&approved.path))
    {
        check_attributes(part)?;
    }
    let identity = identity(&meta, &volume_uuid(&file)?);

    // Attributes were read by path; make sure they belong to the open file.
    let at_path = fs::symlink_metadata(path)?;
    if (at_path.dev(), at_path.ino()) != (meta.dev(), meta.ino()) {
        return Err(Rejection::Io(io::Error::other(
            "file was replaced during the check",
        )));
    }
    Ok(Candidate {
        file,
        parent,
        name,
        identity,
    })
}

/// Rejects places by name that attributes do not reliably reveal.
fn check_location(path: &Path) -> Result<(), Rejection> {
    let parts: Vec<_> = path.iter().collect();
    if parts.iter().any(|p| *p == ".Trash" || *p == ".Trashes") {
        return Err(Rejection::InTrash);
    }
    let cloud =
        |w: &[&OsStr]| w[0] == "Library" && (w[1] == "Mobile Documents" || w[1] == "CloudStorage");
    if parts.windows(2).any(cloud) {
        return Err(Rejection::CloudManaged);
    }
    Ok(())
}

fn check_attributes(path: &Path) -> Result<(), Rejection> {
    // SAFETY: reading Foundation's constant string globals.
    let checks = unsafe {
        [
            (NSURLIsHiddenKey, Rejection::Hidden),
            (NSURLIsPackageKey, Rejection::Package),
            (NSURLIsAliasFileKey, Rejection::Alias),
            (NSURLIsUbiquitousItemKey, Rejection::CloudManaged),
        ]
    };
    for (key, rejection) in checks {
        if resource_flag(path, key)? {
            return Err(rejection);
        }
    }
    Ok(())
}

fn identity(meta: &Metadata, volume_uuid: &str) -> FileIdentity {
    FileIdentity {
        id: ObjectId {
            volume_uuid: volume_uuid.to_owned(),
            inode: meta.ino(),
            created: (meta.st_birthtime(), meta.st_birthtime_nsec()),
        },
        size: meta.size(),
        modified: (meta.mtime(), meta.mtime_nsec()),
    }
}

fn object_id(file: &File) -> Result<ObjectId, Rejection> {
    Ok(identity(&file.metadata()?, &volume_uuid(file)?).id)
}

/// Returns the volume's UUID, which survives restarts, if the volume is supported.
fn volume_uuid(file: &File) -> Result<String, Rejection> {
    // SAFETY: statfs is plain data, for which all zeros is valid.
    let mut info: libc::statfs = unsafe { std::mem::zeroed() };
    // SAFETY: the descriptor is open and `info` is a valid, writable statfs.
    if unsafe { libc::fstatfs(file.as_raw_fd(), &mut info) } != 0 {
        return Err(io::Error::last_os_error().into());
    }
    // SAFETY: the kernel NUL-terminates both names inside their arrays.
    let (kind, mount) = unsafe {
        (
            CStr::from_ptr(info.f_fstypename.as_ptr()),
            CStr::from_ptr(info.f_mntonname.as_ptr()),
        )
    };
    let mount = Path::new(OsStr::from_bytes(mount.to_bytes()));
    // SAFETY: reading Foundation's constant string globals.
    let (internal, ejectable, removable, uuid) = unsafe {
        (
            NSURLVolumeIsInternalKey,
            NSURLVolumeIsEjectableKey,
            NSURLVolumeIsRemovableKey,
            NSURLVolumeUUIDStringKey,
        )
    };
    let supported = kind == c"apfs"
        && info.f_flags & libc::MNT_LOCAL as u32 != 0
        && resource_flag(mount, internal)?
        && !resource_flag(mount, ejectable)?
        && !resource_flag(mount, removable)?;
    if !supported {
        return Err(Rejection::UnsupportedVolume);
    }
    resource(mount, uuid)?
        .and_then(|value| value.downcast::<NSString>().ok())
        .map(|uuid| uuid.to_string())
        .ok_or(Rejection::UnsupportedVolume)
}

fn resource(path: &Path, key: &NSURLResourceKey) -> io::Result<Option<Retained<AnyObject>>> {
    let url = NSURL::from_file_path(path).ok_or(io::ErrorKind::InvalidInput)?;
    let mut value = None;
    // SAFETY: `key` is one of Foundation's keys and callers check the value's class.
    unsafe { url.getResourceValue_forKey_error(&mut value, key) }
        .map_err(|error| io::Error::other(error.localizedDescription().to_string()))?;
    Ok(value)
}

fn resource_flag(path: &Path, key: &NSURLResourceKey) -> io::Result<bool> {
    let value = resource(path, key)?.and_then(|value| value.downcast::<NSNumber>().ok());
    Ok(value.is_some_and(|flag| flag.as_bool()))
}

fn open_dir(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW_ANY)
        .open(path)
}

/// Opens `path` below `dir`, refusing any symlink on the way.
fn open_at(dir: &File, path: &CStr, flags: libc::c_int) -> io::Result<File> {
    let flags = libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NOFOLLOW_ANY | flags;
    // SAFETY: the descriptor is open and `path` is NUL-terminated.
    let fd = unsafe { libc::openat(dir.as_raw_fd(), path.as_ptr(), flags) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `fd` was just opened and nothing else owns it.
    Ok(unsafe { File::from_raw_fd(fd) })
}

/// Moves an item between directories without ever replacing an existing one.
fn rename_exclusive(from: &File, old: &CStr, to: &File, new: &CStr) -> io::Result<()> {
    // SAFETY: both descriptors are open and both names are NUL-terminated.
    let result = unsafe {
        libc::renameatx_np(
            from.as_raw_fd(),
            old.as_ptr(),
            to.as_raw_fd(),
            new.as_ptr(),
            libc::RENAME_EXCL | RENAME_NOFOLLOW_ANY,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn trash_item(path: &Path) -> Result<PathBuf, String> {
    let url = NSURL::from_file_path(path).ok_or("path cannot be expressed as a URL")?;
    let mut result = None;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, Some(&mut result))
        .map_err(|error| error.localizedDescription().to_string())?;
    // Without a location the check that follows fails, and the caller is told so.
    Ok(result
        .and_then(|url| url.to_file_path())
        .unwrap_or_default())
}

fn c_string(text: &OsStr) -> io::Result<CString> {
    Ok(CString::new(text.as_bytes())?)
}
