use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::*;
use objc2_foundation::*;
use std::cell::Cell;
use std::ffi::c_void;
use std::path::PathBuf;

/// Lets the user pick folders in a sheet on `window`, then calls `done`. An empty list means that
/// the user picked nothing. Returns at once. Call on the main thread.
///
/// # Safety
/// `window` must be a live `NSWindow`.
pub unsafe fn choose_folders(window: *mut c_void, done: impl FnOnce(Vec<PathBuf>) + 'static) {
    let mtm = MainThreadMarker::new().expect("the folder picker needs the main thread");
    // SAFETY: the caller passes a live window, and `retain` accepts null.
    let Some(window) = (unsafe { Retained::retain(window.cast::<NSWindow>()) }) else {
        return done(vec![]);
    };
    let panel = NSOpenPanel::openPanel(mtm);
    panel.setCanChooseDirectories(true);
    panel.setCanChooseFiles(false);
    panel.setAllowsMultipleSelection(true);
    panel.setMessage(Some(&NSString::from_str(
        "Choose folders for Lapse to watch. It asks about files that arrive from now on.",
    )));
    panel.setPrompt(Some(&NSString::from_str("Watch")));

    let done = Cell::new(Some(done));
    let picked = panel.clone();
    let block = RcBlock::new(move |response: NSModalResponse| {
        let urls = picked.URLs();
        let paths = urls.iter().filter_map(|url| url.to_file_path());
        if let Some(done) = done.take() {
            done(if response == NSModalResponseOK {
                paths.collect()
            } else {
                vec![]
            });
        }
    });
    panel.beginSheetModalForWindow_completionHandler(&window, &block);
}
