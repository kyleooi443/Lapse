use chrono::DateTime;
use lapse_agent::app::{App, Window};
use lapse_agent::desk::{Action, Before, Outcome};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use tauri::State;

/// One command at a time, so the window never waits for a lock that it holds itself.
struct Lapse(Mutex<App>);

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
    reply(background_part().and_then(|program| app.turn_on(&program, &app.downloads(), None)))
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
        .invoke_handler(tauri::generate_handler![
            read,
            act,
            undo,
            set_paused,
            set_ask_new,
            set_remind,
            set_watching
        ])
        .run(tauri::generate_context!())
        .expect("cannot open the Lapse window");
}
