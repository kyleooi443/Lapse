use super::*;
use crate::engine::Found;
use crate::engine::tests::FakeDisk;
use chrono::TimeDelta;
use lapse_core::clock::FakeClock;
use std::path::Path;
use tempfile::TempDir;

struct Fixture {
    _dir: TempDir,
    store: Store,
    clock: FakeClock,
    disk: FakeDisk,
}

impl Fixture {
    /// One file from before Lapse was installed, and one from after.
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let now = "2026-12-24T10:00:00Z".parse().unwrap();
        let f = Self {
            store: Store::open(&dir.path().join("lapse.db")).unwrap(),
            _dir: dir,
            clock: FakeClock::new(now),
            disk: FakeDisk::default(),
        };
        for (id, name, added) in [(1, "old.pdf", -9), (2, "new.png", 9)] {
            f.disk.files.borrow_mut().push(Found {
                info: FileInfo {
                    path: Path::new("/me/Downloads").join(name),
                    platform_reference: vec![],
                    volume_id: vec![1],
                    resource_id: vec![id],
                    size_bytes: 10,
                    modified_at_ns: 1,
                },
                added_at: now + TimeDelta::minutes(added),
                is_new: added > 0,
            });
        }
        f.clock.advance(TimeDelta::hours(1));
        f
    }

    fn desk(&mut self) -> Desk<'_, FakeClock, FakeDisk> {
        Desk {
            store: &mut self.store,
            clock: &self.clock,
            disk: &self.disk,
        }
    }

    fn item(&mut self, name: &str) -> Item {
        let files = self.desk().snapshot().unwrap().files;
        files.into_iter().find(|f| f.name == name).unwrap()
    }

    fn view(&mut self, name: &str) -> View {
        self.item(name).state
    }

    fn act(&mut self, action: Action, name: &str) -> Outcome {
        let id = self.item(name).id;
        let until = self.clock.now() + TimeDelta::days(7);
        self.desk().act(action, &[id], Some(until)).unwrap()
    }

    fn events(&mut self) -> Vec<&'static str> {
        let history = self.desk().snapshot().unwrap().history;
        history.iter().map(|e| e.kind).collect()
    }

    /// Edits the file after it was scheduled, then lets its deadline pass.
    fn review(&mut self, name: &str) {
        self.act(Action::Keep, name);
        self.clock.advance(TimeDelta::days(8));
        self.store.reconcile(&self.clock).unwrap();
        assert_eq!(self.view(name), View::Review);
    }
}

#[test]
fn shows_older_files_without_asking_about_them() {
    let mut f = Fixture::new();
    let old = f.item("old.pdf");
    assert_eq!(
        (old.state, old.folder.as_str()),
        (View::Untracked, "Downloads")
    );
    assert_eq!(f.view("new.png"), View::New);
    assert!(
        f.store.files().unwrap().is_empty(),
        "looking must not track"
    );
}

#[test]
fn a_choice_keeps_the_same_id_and_is_in_history() {
    let mut f = Fixture::new();
    for name in ["old.pdf", "new.png"] {
        let before = f.item(name);
        assert_eq!(f.act(Action::Keep, name).changed, [before.id.as_str()]);
        let after = f.item(name);
        assert_eq!((after.id, after.state), (before.id, View::Scheduled));
        let now = f.clock.now();
        assert_eq!(after.scheduled_at, Some(now.timestamp_millis()));
        let expires = (now + TimeDelta::days(7)).timestamp_millis();
        assert_eq!(after.expires_at, Some(expires));
    }
    assert_eq!(f.events(), ["scheduled", "scheduled"]);
}

#[test]
fn each_action_changes_only_files_it_fits() {
    let mut f = Fixture::new();
    for (action, view) in [
        (Action::Protect, View::Protected),
        (Action::Unprotect, View::New),
        (Action::Dismiss, View::Untracked),
        (Action::Keep, View::Scheduled),
        (Action::Cancel, View::Untracked),
    ] {
        assert_eq!(f.act(action, "new.png").changed.len(), 1, "{action:?}");
        assert_eq!(f.view("new.png"), view, "{action:?}");
    }
    for action in [
        Action::Unprotect,
        Action::Cancel,
        Action::Trash,
        Action::Restore,
    ] {
        assert_eq!(f.act(action, "old.pdf"), Outcome::default(), "{action:?}");
    }
    assert!(f.disk.trashed.borrow().is_empty());
}

#[test]
fn a_protected_file_cannot_be_scheduled() {
    let mut f = Fixture::new();
    f.act(Action::Protect, "new.png");
    assert_eq!(f.act(Action::Keep, "new.png"), Outcome::default());
    assert_eq!(f.view("new.png"), View::Protected);
}

#[test]
fn undo_goes_back_to_what_each_file_was() {
    let mut f = Fixture::new();
    let to = [
        (None, Action::Keep),
        (None, Action::Protect),
        (None, Action::Dismiss),
        (Some(Action::Keep), Action::Protect),
        (Some(Action::Keep), Action::Cancel),
        (Some(Action::Protect), Action::Unprotect),
    ];
    for (setup, action) in to {
        if let Some(setup) = setup {
            f.act(setup, "new.png");
        }
        let before = f.item("new.png");
        f.act(action, "new.png");
        assert_ne!(f.view("new.png"), before.state);
        let target = Before {
            id: before.id.clone(),
            state: before.state,
            expires_at: before.expires_at,
        };
        f.desk().undo(&[target]).unwrap();
        let after = f.item("new.png");
        assert_eq!(
            (after.state, after.expires_at),
            (before.state, before.expires_at),
            "{setup:?} {action:?}"
        );
        // Back to a new file for the next round.
        if after.state != View::New {
            let id = before.id;
            let fresh = Before {
                id,
                state: View::New,
                expires_at: None,
            };
            f.desk().undo(&[fresh]).unwrap();
        }
    }
}

#[test]
fn only_a_reviewed_file_goes_to_trash() {
    let mut f = Fixture::new();
    f.act(Action::Keep, "new.png");
    assert_eq!(f.act(Action::Trash, "new.png"), Outcome::default());
    f.review("old.pdf");
    assert_eq!(
        f.item("old.pdf").reason,
        Some("Its time passed while Lapse could not run.")
    );
    assert_eq!(f.act(Action::Trash, "old.pdf").changed.len(), 1);
    assert_eq!(f.view("old.pdf"), View::Trashed);
    assert_eq!(f.disk.trashed.borrow().len(), 1);
    assert_eq!(f.events()[0], "trashed");
}

#[test]
fn restore_puts_the_file_back_without_a_deadline() {
    let mut f = Fixture::new();
    f.disk.trash_is_open.set(true);
    f.review("new.png");
    f.act(Action::Trash, "new.png");
    assert_eq!(f.act(Action::Restore, "new.png").changed.len(), 1);
    let item = f.item("new.png");
    assert_eq!((item.state, item.expires_at), (View::Untracked, None));
}

#[test]
fn a_locked_trash_is_reported_and_changes_nothing() {
    let mut f = Fixture::new();
    f.review("new.png");
    f.act(Action::Trash, "new.png");
    let outcome = f.act(Action::Restore, "new.png");
    assert_eq!(outcome.locked_in_trash, Some("/trash/new.png".into()));
    assert_eq!(f.view("new.png"), View::Trashed);
}

#[test]
fn a_deleted_file_is_shown_as_gone() {
    let mut f = Fixture::new();
    f.act(Action::Keep, "new.png");
    f.disk
        .files
        .borrow_mut()
        .retain(|x| !x.info.path.ends_with("new.png"));
    let item = f.item("new.png");
    assert_eq!((item.state, item.expires_at), (View::Missing, None));
}

#[test]
fn a_refused_removal_does_not_hide_an_edit() {
    let mut f = Fixture::new();
    f.act(Action::Keep, "new.png");
    f.disk.files.borrow_mut()[1].info.size_bytes = 99;
    // A window that still shows an older list can ask for this.
    assert_eq!(f.act(Action::Trash, "new.png"), Outcome::default());
    let file = f.store.files().unwrap().remove(0);
    assert_eq!(f.disk.check(&file.info), FileCheck::Changed);
}

#[test]
fn files_in_a_folder_that_is_no_longer_watched_are_not_called_missing() {
    let mut f = Fixture::new();
    f.act(Action::Protect, "new.png");
    let files = f.disk.files.take();
    f.disk.unwatched.set(true);
    assert_eq!(f.view("new.png"), View::Unwatched);
    // Watched again: the choice still counts.
    f.disk.files.replace(files);
    f.disk.unwatched.set(false);
    assert_eq!(f.view("new.png"), View::Protected);
}
