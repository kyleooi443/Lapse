//! The background part of Lapse. The system starts it for a new download or a deadline; it stops
//! when done.

#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    match cli::main() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("lapse: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// Windows needs a small watcher for new files (it has no start-on-change trigger like launchd),
/// Task Scheduler for deadlines, and its own `Disk` and `Ask`. The engine and desk are shared.
#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("lapse: this prototype only runs on macOS so far");
    std::process::exit(1);
}

#[cfg(target_os = "macos")]
mod cli {
    use chrono::Local;
    use lapse_agent::app::App;
    use lapse_agent::macos::load_folder;
    use std::error::Error;
    use std::path::{Path, PathBuf};

    const USAGE: &str = "Usage:
  lapse-agent install <folder> [--demo]   Ask about new files in this folder
  lapse-agent status                      Show tracked files
  lapse-agent uninstall                   Stop Lapse. Files stay where they are
  lapse-agent run                         Used by macOS
Options:
  --demo          Adds a five-minute choice
  --home <dir>    Keeps everything in this folder, for testing";

    pub fn main() -> Result<(), Box<dyn Error>> {
        let mut args: Vec<String> = std::env::args().skip(1).collect();
        let demo = args.iter().position(|a| a == "--demo");
        if let Some(at) = demo {
            args.remove(at);
        }
        let mut test_home = None;
        if let Some(at) = args.iter().position(|a| a == "--home") {
            let dir = args.get(at + 1).ok_or("--home needs a folder")?;
            test_home = Some(PathBuf::from(dir));
            args.drain(at..at + 2);
        }
        let app = App::locate(test_home.as_deref())?;
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        match args[..] {
            ["install", folder] => {
                let program = std::env::current_exe()?;
                app.turn_on(&program, Path::new(folder), Some(demo.is_some()))?;
                println!("Lapse will ask about new files in {folder}.");
                Ok(())
            }
            ["run"] => app.run(),
            ["status"] => status(&app),
            ["uninstall"] => {
                app.turn_off()?;
                println!("Lapse is off. Your files were not touched.");
                Ok(())
            }
            _ => Err(USAGE.into()),
        }
    }

    fn status(app: &App) -> Result<(), Box<dyn Error>> {
        let store = app.store()?;
        match load_folder(&store)? {
            Some(folder) if app.jobs.is_on() => println!("Watching {}", folder.path.display()),
            _ => println!("Not installed"),
        }
        for file in store.files()? {
            let when = file.record.schedule().map_or(String::new(), |s| {
                let at = s.expires_at().with_timezone(&Local);
                format!(", expires {}", at.format("%b %-d %H:%M:%S"))
            });
            println!(
                "{:?}{when}: {}",
                file.record.state(),
                file.info.path.display()
            );
        }
        Ok(())
    }
}
