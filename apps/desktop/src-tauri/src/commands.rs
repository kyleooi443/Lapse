use chrono::DateTime;
use lapse_agent::app::{App, Window};
use lapse_agent::desk::{Action, Before, Outcome};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use tauri::{State, WebviewWindow};

/// One command at a time, so the window never waits for a lock that it holds itself.
struct Lapse(Mutex<App>);

/// Held while the folder picker is open.
struct Picker(Mutex<()>);

type Reply<T> = Result<T, String>;

impl Lapse {
    fn app(&self) -> MutexGuard<'_, App> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn reply<T>(result: Result<T, Box<dyn std::error::Error>>) -> Reply<T> {
    result.map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn read(lapse: State<Lapse>) -> Reply<Window> {
    reply(background_part().and_then(|program| lapse.app().window(&program)))
}

/// `until` is in milliseconds since 1970 UTC.
#[tauri::command(async)]
fn act(
    lapse: State<Lapse>,
    action: Action,
    ids: Vec<String>,
    until: Option<i64>,
) -> Reply<Outcome> {
    let until = until.and_then(DateTime::from_timestamp_millis);
    reply(lapse.app().act(action, &ids, until))
}

#[tauri::command(async)]
fn undo(lapse: State<Lapse>, before: Vec<Before>) -> Reply<Outcome> {
    reply(lapse.app().undo(&before))
}

#[tauri::command(async)]
fn set_paused(lapse: State<Lapse>, on: bool) -> Reply<()> {
    reply(lapse.app().set_paused(on))
}

#[tauri::command(async)]
fn set_ask_new(lapse: State<Lapse>, on: bool) -> Reply<()> {
    reply(lapse.app().set_ask_new(on))
}

#[tauri::command(async)]
fn set_remind(lapse: State<Lapse>, on: bool) -> Reply<()> {
    reply(lapse.app().set_remind(on))
}

#[tauri::command(async)]
fn set_watching(lapse: State<Lapse>, on: bool) -> Reply<()> {
    let app = lapse.app();
    if !on {
        return reply(app.turn_off());
    }
    reply(background_part().and_then(|program| app.turn_on(&program, None, None)))
}

/// Shows the system's folder picker, so the page never names a path. Returns the names of the
/// folders that were added.
#[tauri::command(async)]
fn add_folders(
    window: WebviewWindow,
    lapse: State<Lapse>,
    picker: State<Picker>,
) -> Reply<Vec<String>> {
    // A second click while the picker opens does nothing.
    let Ok(_open) = picker.0.try_lock() else {
        return Ok(vec![]);
    };
    let paths = reply(choose_folders(&window))?;
    if paths.is_empty() {
        return Ok(vec![]);
    }
    reply(lapse.app().add_folders(&paths))?;
    let names = paths.iter().filter_map(|path| path.file_name());
    Ok(names
        .map(|name| name.to_string_lossy().into_owned())
        .collect())
}

#[tauri::command(async)]
fn remove_folder(lapse: State<Lapse>, id: String) -> Reply<()> {
    reply(lapse.app().remove_folder(&id))
}

#[cfg(windows)]
fn choose_folders(window: &WebviewWindow) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    let owner = window.hwnd()?.0 as isize;
    Ok(lapse_popup::choose_folders(Some(owner))?)
}

#[cfg(target_os = "macos")]
fn choose_folders(window: &WebviewWindow) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    let (send, picked) = std::sync::mpsc::channel();
    let owner = window.clone();
    window.run_on_main_thread(move || {
        if let Ok(owner) = owner.ns_window() {
            // SAFETY: Tauri returns its live window, on the main thread.
            unsafe { lapse_popup::choose_folders(owner, move |paths| drop(send.send(paths))) };
        }
    })?;
    // Nothing arrives if the window closed meanwhile.
    Ok(picked.recv().unwrap_or_default())
}

/// The program that Windows starts. It is next to this one.
#[cfg(windows)]
fn background_part() -> Result<PathBuf, Box<dyn std::error::Error>> {
    Ok(std::env::current_exe()?.with_file_name("lapse-agent.exe"))
}

/// The program that macOS starts. It is its own app inside this one, without a Dock icon.
#[cfg(target_os = "macos")]
fn background_part() -> Result<PathBuf, Box<dyn std::error::Error>> {
    let window = std::env::current_exe()?;
    let contents = window.ancestors().nth(2).ok_or("Lapse is not in an app")?;
    Ok(contents.join("Helpers/Lapse Agent.app/Contents/MacOS/lapse-agent"))
}

pub fn start() {
    // For testing: keeps everything in one folder, away from the real data.
    let mut args = std::env::args().skip_while(|a| a != "--home").skip(1);
    let home = args.next().map(PathBuf::from);
    let app = App::locate(home.as_deref()).expect("cannot open the Lapse folder");
    tauri::Builder::default()
        .manage(Lapse(Mutex::new(app)))
        .manage(Picker(Mutex::new(())))
        .invoke_handler(tauri::generate_handler![
            read,
            act,
            undo,
            set_paused,
            set_ask_new,
            set_remind,
            set_watching,
            add_folders,
            remove_folder
        ])
        .run(tauri::generate_context!())
        .expect("cannot open the Lapse window");
}
