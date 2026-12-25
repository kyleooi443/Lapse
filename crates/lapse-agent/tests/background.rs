//! The whole background cycle with the real system service, in a throwaway folder. Answers come
//! from a file, so no popup shows. Ignored by default: it registers a background job for a moment.
#![cfg(any(target_os = "macos", windows))]

use lapse_agent::app::App;
#[cfg(windows)]
use lapse_agent::desk::Action;
use lapse_agent::desk::View;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const NAME: &str = if cfg!(windows) {
    "lapse-agent.exe"
} else {
    "lapse-agent"
};

/// Turns the job off, even when a check fails.
struct Off<'a>(&'a App);

impl Drop for Off<'_> {
    fn drop(&mut self) {
        let _ = self.0.turn_off();
    }
}

fn wait_until(app: &App, program: &Path, what: &str, done: impl Fn(&[(String, View)]) -> bool) {
    let give_up = Instant::now() + Duration::from_secs(25);
    loop {
        let window = app.window(program).unwrap();
        let files: Vec<_> = window
            .snapshot
            .files
            .iter()
            .map(|f| (f.name.clone(), f.state))
            .collect();
        if done(&files) {
            return;
        }
        assert!(Instant::now() < give_up, "{what}: {files:?}");
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn has(files: &[(String, View)], name: &str, state: View) -> bool {
    files.iter().any(|(n, s)| n == name && *s == state)
}

#[test]
#[ignore = "registers a background job for a moment"]
fn lapse_works_in_the_background_and_after_a_move() {
    // Not the temporary folder: Lapse refuses to run from there on Windows.
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let temp = tempfile::tempdir_in(base).unwrap();
    let home = temp.path().join("home");
    let downloads = home.join("Downloads");
    fs::create_dir_all(&downloads).unwrap();
    fs::write(home.join("answers"), "1 day").unwrap();
    fs::write(downloads.join("before.txt"), "old").unwrap();
    let place = |name: &str| {
        let dir = temp.path().join(name);
        fs::create_dir(&dir).unwrap();
        let program = dir.join(NAME);
        fs::copy(env!("CARGO_BIN_EXE_lapse-agent"), &program).unwrap();
        program.canonicalize().unwrap()
    };
    let old = place("old");

    let app = App::locate(Some(&home)).unwrap();
    app.turn_on(&old, None, None).unwrap();
    let _off = Off(&app);
    assert!(app.window(&old).unwrap().watching);
    std::thread::sleep(Duration::from_secs(3));
    fs::write(downloads.join("one.txt"), "1").unwrap();
    wait_until(&app, &old, "a new file is asked about", |files| {
        has(files, "one.txt", View::Scheduled)
    });
    let asked = fs::read_to_string(home.join("asked")).unwrap();
    assert!(!asked.contains("before.txt"), "{asked}");

    // A second folder, added while Lapse is on.
    // Windows allows only the home folder on its own drive, and the project may be elsewhere.
    #[cfg(windows)]
    let own = tempfile::tempdir_in(std::env::home_dir().unwrap()).unwrap();
    #[cfg(windows)]
    let desktop = own.path().canonicalize().unwrap().join("Desktop");
    #[cfg(not(windows))]
    let desktop = temp.path().join("Desktop");
    fs::create_dir(&desktop).unwrap();
    fs::write(desktop.join("older.txt"), "old").unwrap();
    std::thread::sleep(Duration::from_secs(1));
    app.add_folders(std::slice::from_ref(&desktop)).unwrap();
    std::thread::sleep(Duration::from_secs(3));
    for (folder, name) in [(&desktop, "three.txt"), (&downloads, "four.txt")] {
        fs::write(folder.join(name), "3").unwrap();
        wait_until(&app, &old, "both folders are watched", |files| {
            has(files, name, View::Scheduled)
        });
    }
    let folders = app.window(&old).unwrap().folders;
    let id = &folders.iter().find(|f| f.name == "Desktop").unwrap().id;
    app.remove_folder(id).unwrap();
    wait_until(&app, &old, "a removed folder is left alone", |files| {
        has(files, "three.txt", View::Unwatched) && has(files, "four.txt", View::Scheduled)
    });
    let asked = fs::read_to_string(home.join("asked")).unwrap();
    assert!(!asked.contains("older.txt"), "{asked}");
    assert!(desktop.join("three.txt").exists());

    // The app moves. The next look at the window repairs it.
    let new = place("new");
    if cfg!(windows) {
        // Both programs start before either can listen for the signal to stop.
        app.turn_off().unwrap();
        let watch = fs::File::create(home.join("watch.lock")).unwrap();
        let give_up = Instant::now() + Duration::from_secs(10);
        while watch.try_lock().is_err() {
            assert!(Instant::now() < give_up, "it does not stop");
            std::thread::sleep(Duration::from_millis(100));
        }
        app.turn_on(&old, None, None).unwrap();
        app.window(&new).unwrap();
        std::thread::sleep(Duration::from_secs(1));
    }
    // Windows does not delete a program that still runs.
    let give_up = Instant::now() + Duration::from_secs(10);
    while let Err(error) = fs::remove_dir_all(old.parent().unwrap()) {
        assert!(Instant::now() < give_up, "the old one still runs: {error}");
        std::thread::sleep(Duration::from_millis(200));
        // While Lapse is busy, the next look repairs the move.
        app.window(&new).unwrap();
    }
    // Not while Lapse is busy: then the next look does it.
    let give_up = Instant::now() + Duration::from_secs(10);
    while !app.window(&new).unwrap().watching {
        assert!(Instant::now() < give_up, "the move was not repaired");
        std::thread::sleep(Duration::from_millis(200));
    }
    std::thread::sleep(Duration::from_secs(3));
    fs::write(downloads.join("two.txt"), "2").unwrap();
    wait_until(&app, &new, "it still works after the move", |files| {
        has(files, "two.txt", View::Scheduled)
    });

    // macOS starts it in whole minutes and does not let Lapse take files back out of Trash.
    #[cfg(windows)]
    {
        // A file has another id once it is in the Recycle Bin, so this asks each time.
        let id = || {
            let files = app.window(&new).unwrap().snapshot.files;
            files.into_iter().find(|f| f.name == "one.txt").unwrap().id
        };
        let soon = chrono::Utc::now() + chrono::TimeDelta::seconds(3);
        app.act(Action::Keep, &[id()], Some(soon)).unwrap();
        wait_until(&app, &new, "a deadline is met", |files| {
            has(files, "one.txt", View::Trashed)
        });
        assert!(!downloads.join("one.txt").exists());
        let id = id();
        let events = app.store().unwrap().history(&id).unwrap();
        let place = events.into_iter().rev().find_map(|e| e.trash_path).unwrap();
        assert!(place.exists(), "{place:?}");
        let outcome = app
            .act(Action::Restore, std::slice::from_ref(&id), None)
            .unwrap();
        if !downloads.join("one.txt").exists() {
            let again = lapse_platform::move_exclusive(&place, &downloads.join("one.txt"));
            let window = app.window(&new).unwrap().snapshot;
            panic!(
                "{outcome:?}, then {again:?}, {:?}, {:?}",
                window.files, window.history
            );
        }
        assert_eq!(fs::read_to_string(downloads.join("one.txt")).unwrap(), "1");
    }

    app.turn_off().unwrap();
    assert!(!app.window(&new).unwrap().watching);
    let log = fs::read_to_string(home.join("lapse.log")).unwrap_or_default();
    assert_eq!(log, "");
}
