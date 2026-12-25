use std::path::PathBuf;
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::core::{HRESULT, Result, w};

/// Lets the user pick folders in front of `window`, a handle. An empty list means that the user
/// picked nothing. Waits for the answer, so do not call it on the thread of `window`.
pub fn choose_folders(window: Option<isize>) -> Result<Vec<PathBuf>> {
    // The dialog needs a thread that is set up its own way.
    std::thread::spawn(move || {
        // SAFETY: paired with `CoUninitialize`, after everything that `pick` made is gone.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok()?;
            let picked = pick(window.map(|window| HWND(window as *mut _)));
            CoUninitialize();
            picked
        }
    })
    .join()
    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

/// # Safety
/// COM must be running on this thread.
unsafe fn pick(window: Option<HWND>) -> Result<Vec<PathBuf>> {
    // SAFETY: every object is alive while it is used, and each name is freed once.
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        let options = dialog.GetOptions()?;
        dialog
            .SetOptions(options | FOS_PICKFOLDERS | FOS_ALLOWMULTISELECT | FOS_FORCEFILESYSTEM)?;
        dialog.SetTitle(w!("Choose folders for Lapse to watch"))?;
        dialog.SetOkButtonLabel(w!("Watch"))?;
        if let Err(error) = dialog.Show(window) {
            let cancelled = error.code() == HRESULT::from_win32(ERROR_CANCELLED.0);
            return if cancelled { Ok(vec![]) } else { Err(error) };
        }
        let items = dialog.GetResults()?;
        let mut folders = Vec::new();
        for index in 0..items.GetCount()? {
            let name = items.GetItemAt(index)?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = String::from_utf16_lossy(name.as_wide());
            CoTaskMemFree(Some(name.0 as *const _));
            folders.push(path.into());
        }
        Ok(folders)
    }
}
