//! The background part of Lapse. The system starts it for a new download or a deadline; it stops
//! when done. On Windows it sleeps in between.
// No console window at sign-in.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(any(target_os = "macos", windows))]
fn main() -> std::process::ExitCode {
    match cli::main() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("lapse: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
fn main() {
    eprintln!("lapse: runs on macOS and Windows only");
    std::process::exit(1);
}

#[cfg(any(target_os = "macos", windows))]
mod cli {
    use chrono::Local;
    use lapse_agent::app::App;
    use lapse_agent::disk::load_folders;
    use std::error::Error;
    use std::path::PathBuf;

    const USAGE: &str = "Usage:
  lapse-agent install <folder>... [--demo] Ask about new files in these folders
  lapse-agent status                      Show tracked files
  lapse-agent uninstall                   Stop Lapse. Files stay where they are
  lapse-agent run                         Used by the system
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
            ["install", ref folders @ ..] if !folders.is_empty() => {
                let program = std::env::current_exe()?;
                let paths: Vec<PathBuf> = folders.iter().map(PathBuf::from).collect();
                app.turn_on(&program, Some(&paths), Some(demo.is_some()))?;
                println!("Lapse will ask about new files in {}.", folders.join(", "));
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
        let folders = load_folders(&store)?;
        if folders.is_empty() || !app.jobs.is_on() {
            println!("Not installed");
        } else {
            for folder in folders {
                println!("Watching {}", folder.dir.path.display());
            }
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
