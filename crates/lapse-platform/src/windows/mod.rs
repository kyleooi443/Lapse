use crate::{ApprovedDir, FileIdentity, ObjectId, Reason, Rejection, Removal, mismatch};
use std::ffi::{OsStr, OsString, c_void};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;
use windows::Win32::Foundation::{E_ABORT, HANDLE};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::core::{HRESULT, HSTRING, PCWSTR, PWSTR, Ref, implement};

#[cfg(test)]
mod tests;

/// Set on a deletion that ends in the Recycle Bin. From <shobjidl_core.h>.
const DELETE_RECYCLES: u32 = 0x80;
const TICKS_PER_SECOND: i64 = 10_000_000;
/// From 1601, where Windows starts to count, to 1970.
const EPOCH_SECONDS: i64 = 11_644_473_600;

impl ApprovedDir {
    /// Resolves links once, at approval, then records the real directory.
    pub fn approve(path: &Path) -> Result<Self, Rejection> {
        let path = real_path(path)?;
        check_location(&path)?;
        let (_, info) = open_dir(&path)?;
        Ok(Self { path, id: info.id })
    }
}

/// Resolves links, without the `\\?\` prefix that the Windows shell does not accept.
pub fn real_path(path: &Path) -> io::Result<PathBuf> {
    Ok(plain(path.canonicalize()?))
}

/// Checks that `path` is eligible and returns its identity.
pub fn identify(path: &Path, approved: &ApprovedDir) -> Result<FileIdentity, Rejection> {
    check(path, approved).map(|(_, identity)| identity)
}

/// Moves the file to the Recycle Bin only if it is still `expected`.
///
/// Unlike on macOS there is no staging folder: the Recycle Bin remembers where a file was, and
/// its own Restore has to lead back to the watched folder. What arrived is checked instead.
pub fn move_to_trash(
    path: &Path,
    approved: &ApprovedDir,
    expected: &FileIdentity,
    _staging: &Path,
) -> Removal {
    remove(path, approved, expected, &mut || {})
}

/// `checked` runs between the check and the move, where tests interfere.
fn remove(
    path: &Path,
    approved: &ApprovedDir,
    expected: &FileIdentity,
    checked: &mut dyn FnMut(),
) -> Removal {
    let identity = match check(path, approved) {
        Ok((_, identity)) => identity,
        Err(rejection) => return Removal::NotRemoved(Reason::Rejected(rejection)),
    };
    if let Some(reason) = mismatch(expected, &identity) {
        return Removal::NotRemoved(reason);
    }
    // Refuses a file that a program is writing, and keeps others from writing to it until the end.
    // An open file also keeps its number, so nothing else can get it.
    let _held = match open_unwritten(path) {
        Ok(file) => file,
        Err(error) => return Removal::NotRemoved(Reason::Io(error)),
    };
    checked();
    let location = match recycle(path) {
        Ok(Some(location)) => location,
        Ok(None) => {
            return Removal::Unverified {
                location: PathBuf::new(),
                error: io::Error::other("the Recycle Bin gave no location"),
            };
        }
        // An error after the file has gone must not read as "still there".
        Err(message) => {
            return match check(path, approved) {
                Ok(_) => Removal::NotRemoved(Reason::TrashFailed(message)),
                Err(_) => Removal::Unverified {
                    location: PathBuf::new(),
                    error: io::Error::other(message),
                },
            };
        }
    };
    match open(&location)
        .map_err(Rejection::from)
        .and_then(|file| info(&file))
    {
        Ok(now) if now.id == expected.id => Removal::Trashed { location },
        Ok(_) => Removal::WrongItem { location },
        Err(error) => Removal::Unverified {
            location,
            error: io::Error::other(format!("{error:?}")),
        },
    }
}

/// When the file was created here. Edits and renames do not change it.
///
/// shortcut: Windows keeps no "added" date, so a file moved in from the same drive looks old and
/// is not asked about. A download or a copy is new. Record the known files if that matters.
pub fn added_at(path: &Path) -> io::Result<SystemTime> {
    fs::symlink_metadata(path)?.created()
}

/// Whether a program has the file open for writing. Windows updates the modified time late, so
/// that time alone does not show it.
pub fn is_being_written(path: &Path) -> bool {
    open_unwritten(path).is_err_and(is_sharing_violation)
}

/// Whether a program has the file open in a way that keeps it from the Recycle Bin, as many
/// document and video programs do.
pub fn is_in_use(path: &Path) -> bool {
    OpenOptions::new()
        .access_mode(FILE_GENERIC_READ.0 | DELETE.0)
        .share_mode((FILE_SHARE_READ | FILE_SHARE_DELETE).0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)
        .is_err_and(is_sharing_violation)
}

fn is_sharing_violation(error: io::Error) -> bool {
    const SHARING_VIOLATION: i32 = 32;
    error.raw_os_error() == Some(SHARING_VIOLATION)
}

/// Moves a file without ever replacing an existing item. Both paths must be on one volume.
pub fn move_exclusive(from: &Path, to: &Path) -> io::Result<()> {
    // SAFETY: both strings are NUL-terminated and live through the call.
    unsafe { MoveFileExW(&HSTRING::from(from), &HSTRING::from(to), MOVE_FILE_FLAGS(0)) }?;
    // The Recycle Bin keeps the old path of "$Rabc.png" in "$Iabc.png". Without its file it
    // would show an entry that leads nowhere.
    let note = from
        .file_name()
        .and_then(OsStr::to_str)
        .and_then(|name| name.strip_prefix("$R"))
        .map(|rest| from.with_file_name(format!("$I{rest}")));
    if let Some(note) = note
        && is_in_recycle_bin(from)
    {
        let _ = fs::remove_file(note);
    }
    Ok(())
}

/// The user's Downloads folder, which may have been moved to another drive.
pub fn downloads() -> Option<PathBuf> {
    // SAFETY: the shell allocates the string; it is copied and then freed once.
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let copy = OsString::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.0 as *const c_void));
        Some(copy.into())
    }
}

fn check(path: &Path, approved: &ApprovedDir) -> Result<(File, FileIdentity), Rejection> {
    let relative = path
        .strip_prefix(&approved.path)
        .map_err(|_| Rejection::OutsideApprovedDir)?;
    let mut parts = relative.components().peekable();
    if parts.peek().is_none() || !parts.all(|c| matches!(c, Component::Normal(_))) {
        return Err(Rejection::OutsideApprovedDir);
    }
    check_location(path)?;
    if open_dir(&approved.path)?.1.id != approved.id {
        return Err(Rejection::ApprovedDirChanged);
    }

    let file = open(path)?;
    let info = info(&file)?;
    let has = |flags: FILE_FLAGS_AND_ATTRIBUTES| info.attributes & flags.0 != 0;
    if has(FILE_ATTRIBUTE_OFFLINE
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
    {
        return Err(Rejection::CloudManaged);
    }
    if has(FILE_ATTRIBUTE_REPARSE_POINT) {
        return Err(Rejection::Symlink);
    }
    if has(FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_DEVICE) {
        return Err(Rejection::NotRegularFile);
    }
    if has(FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) {
        return Err(Rejection::Hidden);
    }
    if info.links != 1 {
        return Err(Rejection::HardLinked);
    }
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
    {
        return Err(Rejection::Alias);
    }
    // The handle knows where the file really is, so a link in place of a folder shows here.
    if final_path(&file)? != path {
        return Err(Rejection::Symlink);
    }
    let identity = FileIdentity {
        id: info.id,
        size: info.size,
        modified: info.modified,
    };
    Ok((file, identity))
}

/// Rejects places by name that attributes do not reliably reveal.
fn check_location(path: &Path) -> Result<(), Rejection> {
    if is_in_recycle_bin(path) {
        return Err(Rejection::InTrash);
    }
    let in_onedrive = ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"]
        .iter()
        .filter_map(std::env::var_os)
        .any(|root| !root.is_empty() && path.starts_with(root));
    if in_onedrive {
        return Err(Rejection::CloudManaged);
    }
    Ok(())
}

fn is_in_recycle_bin(path: &Path) -> bool {
    path.iter()
        .any(|part| part.eq_ignore_ascii_case("$Recycle.Bin"))
}

struct Info {
    id: ObjectId,
    size: u64,
    modified: (i64, i64),
    attributes: u32,
    links: u32,
}

fn info(file: &File) -> Result<Info, Rejection> {
    let handle = HANDLE(file.as_raw_handle());
    let mut basic = BY_HANDLE_FILE_INFORMATION::default();
    let mut id = FILE_ID_INFO::default();
    let mut kind = [0; 32];
    // SAFETY: the handle is open, and every buffer is writable with its true size.
    unsafe {
        GetFileInformationByHandle(handle, &mut basic).map_err(io::Error::from)?;
        GetFileInformationByHandleEx(
            handle,
            FileIdInfo,
            (&raw mut id).cast(),
            size_of::<FILE_ID_INFO>() as u32,
        )
        .map_err(io::Error::from)?;
        GetVolumeInformationByHandleW(handle, None, None, None, None, Some(&mut kind))
            .map_err(io::Error::from)?;
    }
    let kind = String::from_utf16_lossy(&kind);
    if !["NTFS", "ReFS"].contains(&kind.trim_end_matches('\0')) {
        return Err(Rejection::UnsupportedVolume);
    }
    let long = |high: u32, low: u32| u64::from(high) << 32 | u64::from(low);
    let time = |t: windows::Win32::Foundation::FILETIME| {
        let ticks = long(t.dwHighDateTime, t.dwLowDateTime) as i64;
        (
            ticks.div_euclid(TICKS_PER_SECOND) - EPOCH_SECONDS,
            ticks.rem_euclid(TICKS_PER_SECOND) * 100,
        )
    };
    Ok(Info {
        id: ObjectId {
            volume_uuid: format!("{:016x}", id.VolumeSerialNumber),
            inode: u128::from_le_bytes(id.FileId.Identifier),
            created: time(basic.ftCreationTime),
        },
        size: long(basic.nFileSizeHigh, basic.nFileSizeLow),
        modified: time(basic.ftLastWriteTime),
        attributes: basic.dwFileAttributes,
        links: basic.nNumberOfLinks,
    })
}

/// Opens a directory on a local, fixed drive.
fn open_dir(path: &Path) -> Result<(File, Info), Rejection> {
    let drive = path.ancestors().last().map(|root| {
        // SAFETY: the string is NUL-terminated and lives through the call.
        unsafe { GetDriveTypeW(&HSTRING::from(root)) }
    });
    const FIXED: u32 = 3;
    if drive != Some(FIXED) {
        return Err(Rejection::UnsupportedVolume);
    }
    let dir = open(path)?;
    let info = info(&dir)?;
    if info.attributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
        return Err(Rejection::Symlink);
    }
    if info.attributes & FILE_ATTRIBUTE_DIRECTORY.0 == 0 {
        return Err(Rejection::Io(io::ErrorKind::NotADirectory.into()));
    }
    if final_path(&dir)? != path {
        return Err(Rejection::ApprovedDirChanged);
    }
    Ok((dir, info))
}

/// Opens an item to look at it, even while it is in use. Opens a link itself, not its target.
fn open(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES.0)
        .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE).0)
        .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
        .open(path)
}

/// Fails with a sharing violation while a program can write to the file.
fn open_unwritten(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .share_mode((FILE_SHARE_READ | FILE_SHARE_DELETE).0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)
}

fn final_path(file: &File) -> io::Result<PathBuf> {
    let mut text = vec![0; 1024];
    loop {
        // SAFETY: the handle is open and `text` is writable.
        let length = unsafe {
            GetFinalPathNameByHandleW(
                HANDLE(file.as_raw_handle()),
                &mut text,
                GETFINALPATHNAMEBYHANDLE_FLAGS(0),
            )
        } as usize;
        match length {
            0 => return Err(io::Error::last_os_error()),
            n if n < text.len() => return Ok(plain(OsString::from_wide(&text[..n]).into())),
            // Too long: this is the size it needs.
            n => text.resize(n + 1, 0),
        }
    }
}

/// `\\?\C:\a` becomes `C:\a`. Other forms, such as a network path, stay.
fn plain(path: PathBuf) -> PathBuf {
    let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    let prefix: Vec<u16> = r"\\?\".encode_utf16().collect();
    match wide.strip_prefix(&prefix[..]) {
        Some(rest) if rest.get(1) == Some(&u16::from(b':')) => OsString::from_wide(rest).into(),
        _ => path,
    }
}

/// Moves whatever is at `path` to the Recycle Bin and returns its place there. It refuses to
/// delete for good, for example when the file is too large for the Recycle Bin.
fn recycle(path: &Path) -> Result<Option<PathBuf>, String> {
    let path = HSTRING::from(path);
    // The shell needs a thread with its own kind of COM, whatever the caller uses.
    let result = std::thread::spawn(move || {
        // SAFETY: COM is started before and stopped after everything that uses it.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok()?;
            let result = recycle_here(&path);
            CoUninitialize();
            result
        }
    })
    .join();
    match result {
        Ok(result) => result.map_err(|error| error.message()),
        Err(_) => Err("the Windows shell stopped".into()),
    }
}

/// # Safety
/// The thread must have started COM.
unsafe fn recycle_here(path: &HSTRING) -> windows::core::Result<Option<PathBuf>> {
    let location = Arc::new(Mutex::new(None));
    let sink: IFileOperationProgressSink = Sink(location.clone()).into();
    // SAFETY: COM is running, and all objects stay on this thread.
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(path, None)?;
        let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        operation.SetOperationFlags(
            FOF_NO_UI | FOF_ALLOWUNDO | FOFX_RECYCLEONDELETE | FOFX_EARLYFAILURE,
        )?;
        operation.DeleteItem(&item, &sink)?;
        operation.PerformOperations()?;
        if operation.GetAnyOperationsAborted()?.as_bool() {
            return Err(E_ABORT.into());
        }
    }
    Ok(location.lock().ok().and_then(|mut found| found.take()))
}

/// Watches one deletion: stops it if it would be permanent, and notes where the file went.
#[implement(IFileOperationProgressSink)]
struct Sink(Arc<Mutex<Option<PathBuf>>>);

type Item<'a> = Ref<'a, IShellItem>;

#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn PreDeleteItem(&self, flags: u32, _: Item) -> windows::core::Result<()> {
        if flags & DELETE_RECYCLES == 0 {
            return Err(E_ABORT.into());
        }
        Ok(())
    }
    fn PostDeleteItem(
        &self,
        _: u32,
        _: Item,
        result: HRESULT,
        created: Item,
    ) -> windows::core::Result<()> {
        if let (true, Some(item)) = (result.is_ok(), created.as_ref()) {
            // SAFETY: the item is valid during this call; the string is copied, then freed once.
            let path = unsafe {
                let text: PWSTR = item.GetDisplayName(SIGDN_FILESYSPATH)?;
                let copy = OsString::from_wide(text.as_wide());
                CoTaskMemFree(Some(text.0 as *const c_void));
                copy
            };
            if let Ok(mut location) = self.0.lock() {
                *location = Some(path.into());
            }
        }
        Ok(())
    }

    // Everything below belongs to operations that Lapse does not start.
    fn StartOperations(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Item, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        _: u32,
        _: Item,
        _: &PCWSTR,
        _: HRESULT,
        _: Item,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, _: Item, _: Item, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        _: u32,
        _: Item,
        _: Item,
        _: &PCWSTR,
        _: HRESULT,
        _: Item,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, _: Item, _: Item, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        _: u32,
        _: Item,
        _: Item,
        _: &PCWSTR,
        _: HRESULT,
        _: Item,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Item, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: Item,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Item,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
}
