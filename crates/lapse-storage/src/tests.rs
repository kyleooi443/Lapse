use crate::names::{state_from_name, state_name};
use crate::store::{MIGRATIONS, migrate};
use crate::*;
use chrono::TimeDelta;
use lapse_core::clock::{Clock, FakeClock};
use lapse_core::file::{Event, State, TransitionError};
use lapse_core::time::Lifespan;
use rusqlite::Connection;
use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

#[derive(Clone)]
enum Behavior {
    Move,
    Fail(TrashError),
    CrashBefore,
    CrashAfter,
}

struct FakeTrash {
    behavior: Behavior,
    moved: RefCell<Vec<PathBuf>>,
    calls: Cell<u32>,
}

impl FakeTrash {
    fn new(behavior: Behavior) -> Self {
        Self {
            behavior,
            moved: RefCell::default(),
            calls: Cell::new(0),
        }
    }
}

impl Trash for FakeTrash {
    fn move_to_trash(&self, path: &Path) -> Result<Option<PathBuf>, TrashError> {
        self.calls.set(self.calls.get() + 1);
        match &self.behavior {
            Behavior::CrashBefore => panic!("simulated crash"),
            Behavior::Fail(error) => return Err(error.clone()),
            Behavior::Move | Behavior::CrashAfter => {}
        }
        self.moved.borrow_mut().push(path.to_owned());
        if let Behavior::CrashAfter = self.behavior {
            panic!("simulated crash");
        }
        Ok(Some(Path::new("/trash").join(path.file_name().unwrap())))
    }
}

struct Fixture {
    dir: TempDir,
    clock: FakeClock,
    store: Option<Store>,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store = Some(Store::open(&dir.path().join("lapse.db")).unwrap());
        let clock = FakeClock::new("2026-12-24T10:00:00Z".parse().unwrap());
        Self { dir, clock, store }
    }

    fn db(&self) -> PathBuf {
        self.dir.path().join("lapse.db")
    }

    fn store(&mut self) -> &mut Store {
        self.store.as_mut().unwrap()
    }

    fn reopen(&mut self) {
        self.store = None;
        self.store = Some(Store::open(&self.db()).unwrap());
    }

    fn send(&mut self, id: &str, event: Event) -> Result<State, Error> {
        let store = self.store.as_mut().unwrap();
        let revision = store.file(id)?.record.revision();
        store.apply(id, event, revision, &self.clock)
    }

    fn state(&self, id: &str) -> State {
        let store = self.store.as_ref().unwrap();
        store.file(id).unwrap().record.state()
    }

    fn scheduled(&mut self, n: u8) -> String {
        let store = self.store.as_mut().unwrap();
        let id = store.add_file(&info(n), &self.clock).unwrap();
        store.apply(&id, Event::Ready, 0, &self.clock).unwrap();
        store
            .schedule(&id, Lifespan::Days7, &info(n), 1, &self.clock)
            .unwrap();
        id
    }

    fn due(&mut self, n: u8) -> String {
        let id = self.scheduled(n);
        let schedule = *self.store().file(&id).unwrap().record.schedule().unwrap();
        self.clock.set(schedule.remind_at());
        self.send(&id, Event::Reminded).unwrap();
        self.clock.set(schedule.expires_at());
        assert_eq!(self.send(&id, Event::DeadlineReached).unwrap(), State::Due);
        id
    }

    fn remove(&mut self, id: &str, op: &str, trash: &FakeTrash) -> Result<State, Error> {
        self.remove_checked(id, op, |_| FileCheck::Verified, trash)
    }

    fn remove_checked(
        &mut self,
        id: &str,
        op: &str,
        check: impl Fn(&FileInfo) -> FileCheck,
        trash: &FakeTrash,
    ) -> Result<State, Error> {
        let store = self.store.as_mut().unwrap();
        let revision = store.file(id)?.record.revision();
        store.remove_due(id, op, revision, &self.clock, check, trash)
    }

    /// Runs a removal that dies inside Trash, then restarts the app.
    fn crash(&mut self, id: &str, trash: &FakeTrash) {
        assert!(catch_unwind(AssertUnwindSafe(|| self.remove(id, "op", trash))).is_err());
        self.reopen();
    }

    fn last(&self, id: &str) -> HistoryEntry {
        let store = self.store.as_ref().unwrap();
        store.history(id).unwrap().pop().unwrap()
    }

    fn intent(&self, id: &str) -> HistoryEntry {
        let history = self.store.as_ref().unwrap().history(id).unwrap();
        history
            .into_iter()
            .find(|e| e.operation_id.is_some())
            .unwrap()
    }
}

fn info(n: u8) -> FileInfo {
    FileInfo {
        path: PathBuf::from(format!("/downloads/file-{n}.zip")),
        platform_reference: vec![1, 2, n],
        volume_id: vec![7],
        resource_id: vec![0, 255, n],
        size_bytes: 1234,
        modified_at_ns: 1_798_000_000_123_456_789,
    }
}

// Storage

#[test]
fn record_survives_reopen_unchanged() {
    let mut f = Fixture::new();
    let id = f.due(1);
    let before = f.store().file(&id).unwrap();
    f.reopen();
    assert_eq!(f.store().file(&id).unwrap(), before);
    assert_eq!(before.info, info(1));
}

#[test]
fn stale_revision_is_rejected() {
    let mut f = Fixture::new();
    let id = f.scheduled(1);
    let result = f
        .store
        .as_mut()
        .unwrap()
        .apply(&id, Event::Cancel, 1, &f.clock);
    assert!(matches!(
        result,
        Err(Error::Transition(TransitionError::StaleRevision))
    ));
    assert_eq!(f.state(&id), State::Scheduled);
}

#[test]
fn unknown_file_is_not_found() {
    let mut f = Fixture::new();
    assert!(matches!(
        f.send("nope", Event::Protect),
        Err(Error::NotFound)
    ));
}

#[test]
fn same_file_cannot_be_tracked_twice() {
    let mut f = Fixture::new();
    let id = f.scheduled(1);
    let again = f.store.as_mut().unwrap().add_file(&info(1), &f.clock);
    assert!(matches!(again, Err(Error::AlreadyTracked)));
    f.send(&id, Event::WentMissing).unwrap();
    f.store
        .as_mut()
        .unwrap()
        .add_file(&info(1), &f.clock)
        .unwrap();
}

#[test]
fn scheduling_and_removal_events_need_their_own_methods() {
    let mut f = Fixture::new();
    let id = f.due(1);
    for event in [
        Event::Schedule(Lifespan::Day1),
        Event::BeginRemoval,
        Event::ConfirmRemoval,
        Event::TrashSucceeded,
        Event::TrashFailed,
    ] {
        assert!(matches!(f.send(&id, event), Err(Error::WrongMethod)));
    }
    assert_eq!(f.state(&id), State::Due);
}

#[test]
fn scheduling_stores_the_new_snapshot() {
    let mut f = Fixture::new();
    let id = f.scheduled(1);
    let edited = FileInfo {
        size_bytes: 99,
        ..info(1)
    };
    let store = f.store.as_mut().unwrap();
    store
        .schedule(&id, Lifespan::Days30, &edited, 2, &f.clock)
        .unwrap();
    let file = store.file(&id).unwrap();
    assert_eq!(file.info, edited);
    let expires_at = file.record.schedule().unwrap().expires_at();
    assert_eq!(expires_at - f.clock.now(), TimeDelta::days(30));
}

#[test]
fn history_records_every_change_in_order() {
    let mut f = Fixture::new();
    let id = f.scheduled(1);
    f.send(&id, Event::Protect).unwrap();
    let history = f.store().history(&id).unwrap();
    let events: Vec<_> = history
        .iter()
        .map(|e| (e.event.as_str(), e.state))
        .collect();
    assert_eq!(
        events,
        [
            ("detected", State::Detected),
            ("ready", State::Pending),
            ("schedule", State::Scheduled),
            ("protect", State::Protected),
        ]
    );
}

#[test]
fn state_and_event_are_saved_together_or_not_at_all() {
    let mut f = Fixture::new();
    let id = f.scheduled(1);
    fail_event(f.store(), "protect");
    let before = f.store().file(&id).unwrap();
    assert!(matches!(f.send(&id, Event::Protect), Err(Error::Sqlite(_))));
    assert_eq!(f.store().file(&id).unwrap(), before);
}

/// Makes the database refuse to record `event`.
fn fail_event(store: &Store, event: &str) {
    store
        .conn
        .execute_batch(&format!(
            "CREATE TRIGGER fail BEFORE INSERT ON events WHEN NEW.type = '{event}'
             BEGIN SELECT RAISE(ABORT, 'disk failure'); END"
        ))
        .unwrap();
}

#[test]
fn database_refuses_a_second_active_schedule() {
    let mut f = Fixture::new();
    f.scheduled(1);
    let insert = "INSERT INTO schedules (file_id, expires_at_utc, reminder_due_at)
                  SELECT id, 2, 1 FROM files";
    assert!(f.store().conn.execute(insert, []).is_err());
}

#[test]
fn database_refuses_a_schedule_on_a_protected_file() {
    let mut f = Fixture::new();
    let id = f.scheduled(1);
    f.send(&id, Event::Protect).unwrap();
    let conn = &f.store().conn;
    let insert = "INSERT INTO schedules (file_id, expires_at_utc, reminder_due_at)
                  SELECT id, 2, 1 FROM files";
    assert!(conn.execute(insert, []).is_err());
    assert!(conn.execute("UPDATE schedules SET active = 1", []).is_err());
}

#[test]
fn database_refuses_protection_while_a_schedule_is_active() {
    let mut f = Fixture::new();
    f.scheduled(1);
    let update = "UPDATE files SET state = 'protected'";
    assert!(f.store().conn.execute(update, []).is_err());
}

#[test]
fn every_state_name_round_trips() {
    use State::*;
    for state in [
        Detected,
        Pending,
        Ignored,
        Scheduled,
        ExpiringSoon,
        Due,
        Deferred,
        ReviewRequired,
        Protected,
        Cancelled,
        MovingToTrash,
        Trashed,
        Failed,
        Restored,
        Missing,
    ] {
        assert_eq!(state_from_name(state_name(state)), Some(state));
    }
}

#[test]
fn pause_survives_reopen() {
    let mut f = Fixture::new();
    assert!(!f.store().paused().unwrap());
    f.store().set_paused(true).unwrap();
    f.reopen();
    assert!(f.store().paused().unwrap());
    f.store().set_paused(false).unwrap();
    f.reopen();
    assert!(!f.store().paused().unwrap());
}

// Opening

#[test]
fn failed_migration_leaves_the_old_version() {
    let mut conn = Connection::open_in_memory().unwrap();
    migrate(&mut conn, MIGRATIONS).unwrap();
    let mut broken = MIGRATIONS.to_vec();
    broken.push("CREATE TABLE extra (a); SELECT nonsense;");
    assert!(migrate(&mut conn, &broken).is_err());
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    let extra: i64 = conn
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE name = 'extra'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!((version, extra), (MIGRATIONS.len() as i64, 0));
}

#[test]
fn newer_database_is_refused() {
    let mut f = Fixture::new();
    f.store()
        .conn
        .execute_batch("PRAGMA user_version = 99")
        .unwrap();
    f.store = None;
    assert!(matches!(Store::open(&f.db()), Err(Error::NewerSchema(99))));
}

#[test]
fn file_that_is_not_a_database_is_refused_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lapse.db");
    let junk = vec![b'x'; 8192];
    std::fs::write(&path, &junk).unwrap();
    assert!(Store::open(&path).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), junk);
}

#[test]
fn damaged_database_is_refused() {
    let mut f = Fixture::new();
    f.scheduled(1);
    f.store = None;
    let mut bytes = std::fs::read(f.db()).unwrap();
    for page in bytes.chunks_mut(4096).skip(1) {
        page[..64].fill(0xAA);
    }
    std::fs::write(f.db(), bytes).unwrap();
    assert!(Store::open(&f.db()).is_err());
}

#[test]
fn impossible_record_is_reported_as_corrupt() {
    let mut f = Fixture::new();
    let id = f.scheduled(1);
    f.store()
        .conn
        .execute("UPDATE schedules SET active = 0", [])
        .unwrap();
    assert!(matches!(f.store().file(&id), Err(Error::Corrupt(_))));
}

#[test]
fn slower_of_two_writers_changes_nothing() {
    let mut f = Fixture::new();
    let id = f.scheduled(1);
    let mut window = Store::open(&f.db()).unwrap();
    let seen = window.file(&id).unwrap().record.revision();
    let clock = FakeClock::new(f.clock.now());
    f.store().apply(&id, Event::Protect, seen, &clock).unwrap();
    let late = window.apply(&id, Event::Cancel, seen, &clock);
    assert!(matches!(
        late,
        Err(Error::Transition(TransitionError::StaleRevision))
    ));
    assert_eq!(window.file(&id).unwrap().record.state(), State::Protected);
}

#[test]
fn events_carry_their_deadline() {
    let mut f = Fixture::new();
    let id = f.scheduled(1);
    let expires_at = f
        .store()
        .file(&id)
        .unwrap()
        .record
        .schedule()
        .map(|s| s.expires_at());
    let events = f.store().events().unwrap();
    let names: Vec<&str> = events.iter().map(|e| e.event.as_str()).collect();
    assert_eq!(names, ["detected", "ready", "schedule"]);
    assert_eq!(events[0].expires_at, None);
    assert_eq!(events[2].expires_at, expires_at);
    assert!(events.iter().all(|e| e.file_id == id));
}

#[cfg(unix)]
#[test]
fn database_is_private_to_the_user() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    let mode = std::fs::metadata(f.db()).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

// Removal

#[test]
fn due_file_moves_to_trash_and_the_result_is_saved() {
    let mut f = Fixture::new();
    let id = f.due(1);
    let trash = FakeTrash::new(Behavior::Move);
    assert_eq!(f.remove(&id, "op", &trash).unwrap(), State::Trashed);
    assert_eq!(*trash.moved.borrow(), [info(1).path]);
    f.reopen();
    assert_eq!(f.state(&id), State::Trashed);
    let intent = f.intent(&id);
    assert_eq!(intent.operation_id.as_deref(), Some("op"));
    assert_eq!(intent.result.as_deref(), Some("trashed"));
    assert_eq!(intent.trash_path, Some(PathBuf::from("/trash/file-1.zip")));
}

#[test]
fn paused_removal_does_nothing() {
    let mut f = Fixture::new();
    let id = f.due(1);
    f.store().set_paused(true).unwrap();
    let trash = FakeTrash::new(Behavior::Move);
    assert!(matches!(f.remove(&id, "op", &trash), Err(Error::Paused)));
    assert_eq!((f.state(&id), trash.calls.get()), (State::Due, 0));
}

#[test]
fn protection_beats_a_waiting_removal() {
    let mut f = Fixture::new();
    let id = f.due(1);
    let store = f.store.as_mut().unwrap();
    let seen = store.file(&id).unwrap().record.revision();
    store.apply(&id, Event::Protect, seen, &f.clock).unwrap();
    let trash = FakeTrash::new(Behavior::Move);
    let ok = |_: &FileInfo| FileCheck::Verified;
    let stale = store.remove_due(&id, "a", seen, &f.clock, ok, &trash);
    assert!(matches!(
        stale,
        Err(Error::Transition(TransitionError::StaleRevision))
    ));
    let fresh = store.remove_due(&id, "b", seen + 1, &f.clock, ok, &trash);
    assert!(matches!(
        fresh,
        Err(Error::Transition(TransitionError::NotAllowed(
            State::Protected
        )))
    ));
    assert_eq!(trash.calls.get(), 0);
}

#[test]
fn unverified_file_is_never_trashed() {
    for (check, state) in [
        (FileCheck::Changed, State::ReviewRequired),
        (FileCheck::NoAccess, State::ReviewRequired),
        (FileCheck::Busy, State::Deferred),
        (FileCheck::Missing, State::Missing),
    ] {
        let mut f = Fixture::new();
        let id = f.due(1);
        let trash = FakeTrash::new(Behavior::Move);
        assert_eq!(
            f.remove_checked(&id, "op", |_| check, &trash).unwrap(),
            state
        );
        assert_eq!((f.state(&id), trash.calls.get()), (state, 0));
        assert!(f.last(&id).reason.is_some());
    }
}

#[test]
fn file_swapped_after_the_intent_is_not_trashed() {
    let mut f = Fixture::new();
    let id = f.due(1);
    let trash = FakeTrash::new(Behavior::Move);
    let checks = Cell::new(0);
    let swapped = |_: &FileInfo| {
        checks.set(checks.get() + 1);
        if checks.get() == 1 {
            FileCheck::Verified
        } else {
            FileCheck::Changed
        }
    };
    let state = f.remove_checked(&id, "op", swapped, &trash).unwrap();
    assert_eq!((state, trash.calls.get()), (State::ReviewRequired, 0));
    assert_eq!(f.intent(&id).result.as_deref(), Some("not_moved"));
}

#[test]
fn trash_failure_is_recorded_and_not_retried() {
    let mut f = Fixture::new();
    let id = f.due(1);
    let trash = FakeTrash::new(Behavior::Fail(TrashError::NotMoved("trash_unavailable")));
    assert_eq!(f.remove(&id, "op", &trash).unwrap(), State::Failed);
    assert_eq!(f.last(&id).reason.as_deref(), Some("trash_unavailable"));
    assert_eq!(f.intent(&id).result.as_deref(), Some("not_moved"));
    assert!(f.remove(&id, "op2", &trash).is_err());
    assert_eq!(trash.calls.get(), 1);
}

#[test]
fn uncertain_trash_result_goes_to_review() {
    let mut f = Fixture::new();
    let id = f.due(1);
    let trash = FakeTrash::new(Behavior::Fail(TrashError::Uncertain {
        reason: "no_reply",
        location: Some("/trash/other".into()),
    }));
    assert_eq!(f.remove(&id, "op", &trash).unwrap(), State::ReviewRequired);
    let intent = f.intent(&id);
    assert_eq!(intent.result.as_deref(), Some("unknown"));
    assert_eq!(intent.trash_path, Some("/trash/other".into()));
}

#[test]
fn new_snapshot_changes_neither_state_nor_deadline() {
    let mut f = Fixture::new();
    let id = f.scheduled(1);
    let before = f.store().file(&id).unwrap();
    let mut renamed = info(1);
    renamed.path = "/downloads/renamed".into();
    f.store().update_info(&id, &renamed).unwrap();
    let after = f.store().file(&id).unwrap();
    assert_eq!((after.record, after.info), (before.record, renamed));
}

#[test]
fn settings_survive_reopen() {
    let mut f = Fixture::new();
    assert_eq!(f.store().setting("folder").unwrap(), None);
    f.store().set_setting("folder", "a").unwrap();
    f.store().set_setting("folder", "b").unwrap();
    f.reopen();
    assert_eq!(f.store().setting("folder").unwrap().as_deref(), Some("b"));
}

#[test]
fn duplicate_operation_id_never_reaches_trash() {
    let mut f = Fixture::new();
    let first = f.due(1);
    let trash = FakeTrash::new(Behavior::Move);
    f.remove(&first, "op", &trash).unwrap();
    let second = f.due(2);
    assert!(matches!(
        f.remove(&second, "op", &trash),
        Err(Error::DuplicateOperation)
    ));
    assert_eq!((f.state(&second), trash.calls.get()), (State::Due, 1));
}

#[test]
fn trash_is_not_called_if_the_intent_cannot_be_saved() {
    let mut f = Fixture::new();
    let id = f.due(1);
    fail_event(f.store(), "begin_removal");
    let trash = FakeTrash::new(Behavior::Move);
    assert!(matches!(f.remove(&id, "op", &trash), Err(Error::Sqlite(_))));
    assert_eq!((f.state(&id), trash.calls.get()), (State::Due, 0));
}

#[test]
fn user_can_confirm_a_reviewed_file_while_paused() {
    let mut f = Fixture::new();
    let id = f.due(1);
    f.send(&id, Event::NeedsReview).unwrap();
    f.store().set_paused(true).unwrap();
    let trash = FakeTrash::new(Behavior::Move);
    let store = f.store.as_mut().unwrap();
    let revision = store.file(&id).unwrap().record.revision();
    let changed = |_: &FileInfo| FileCheck::Changed;
    let state = store.remove_confirmed(&id, "a", revision, &f.clock, changed, &trash);
    assert_eq!(
        (state.unwrap(), trash.calls.get()),
        (State::ReviewRequired, 0)
    );
    let revision = store.file(&id).unwrap().record.revision();
    let ok = |_: &FileInfo| FileCheck::Verified;
    let state = store.remove_confirmed(&id, "b", revision, &f.clock, ok, &trash);
    assert_eq!((state.unwrap(), trash.calls.get()), (State::Trashed, 1));
}

// Crash recovery

#[test]
fn crash_before_the_move_goes_to_review() {
    let mut f = Fixture::new();
    let id = f.due(1);
    let trash = FakeTrash::new(Behavior::CrashBefore);
    f.crash(&id, &trash);
    assert_eq!(f.state(&id), State::MovingToTrash);
    assert_eq!(
        f.store.as_mut().unwrap().reconcile(&f.clock).unwrap(),
        std::slice::from_ref(&id)
    );
    assert_eq!(f.state(&id), State::ReviewRequired);
    assert_eq!(f.intent(&id).result.as_deref(), Some("unknown"));
}

#[test]
fn crash_after_the_move_is_not_repeated() {
    let mut f = Fixture::new();
    let id = f.due(1);
    let trash = FakeTrash::new(Behavior::CrashAfter);
    f.crash(&id, &trash);
    let again = FakeTrash::new(Behavior::Move);
    assert!(f.remove(&id, "op2", &again).is_err());
    f.store.as_mut().unwrap().reconcile(&f.clock).unwrap();
    assert!(f.remove(&id, "op3", &again).is_err());
    assert_eq!(f.state(&id), State::ReviewRequired);
    assert_eq!((trash.calls.get(), again.calls.get()), (1, 0));
}

#[test]
fn unsaved_outcome_goes_to_review_not_a_second_move() {
    let mut f = Fixture::new();
    let id = f.due(1);
    fail_event(f.store(), "trash_succeeded");
    let trash = FakeTrash::new(Behavior::Move);
    assert!(matches!(f.remove(&id, "op", &trash), Err(Error::Sqlite(_))));
    f.reopen();
    f.store.as_mut().unwrap().reconcile(&f.clock).unwrap();
    assert_eq!(
        (f.state(&id), trash.calls.get()),
        (State::ReviewRequired, 1)
    );
}

#[test]
fn missed_deadlines_all_go_to_review() {
    let mut f = Fixture::new();
    let ids = [f.scheduled(1), f.scheduled(2), f.scheduled(3)];
    f.clock.advance(TimeDelta::days(8));
    f.reopen();
    let mut reviewed = f.store.as_mut().unwrap().reconcile(&f.clock).unwrap();
    reviewed.sort();
    let mut expected = ids.to_vec();
    expected.sort();
    assert_eq!(reviewed, expected);
    assert!(ids.iter().all(|id| f.state(id) == State::ReviewRequired));
}

#[test]
fn reconcile_leaves_healthy_files_alone_and_can_repeat() {
    let mut f = Fixture::new();
    let id = f.scheduled(1);
    let before = f.store().file(&id).unwrap();
    assert!(
        f.store
            .as_mut()
            .unwrap()
            .reconcile(&f.clock)
            .unwrap()
            .is_empty()
    );
    assert_eq!(f.store().file(&id).unwrap(), before);
    f.clock.advance(TimeDelta::days(8));
    assert_eq!(
        f.store.as_mut().unwrap().reconcile(&f.clock).unwrap().len(),
        1
    );
    assert!(
        f.store
            .as_mut()
            .unwrap()
            .reconcile(&f.clock)
            .unwrap()
            .is_empty()
    );
}

fn folder(path: &str, id: &str) -> Folder {
    Folder {
        path: path.into(),
        volume: "v".into(),
        object_id: id.into(),
        since: "2026-12-24T10:00:00Z".parse().unwrap(),
    }
}

#[test]
fn the_single_folder_of_an_older_version_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lapse.db");
    let mut conn = rusqlite::Connection::open(&path).unwrap();
    migrate(&mut conn, &MIGRATIONS[..1]).unwrap();
    for (key, value) in [
        ("folder.path", "/me/Downloads"),
        ("folder.volume", "v"),
        ("folder.id", "1 2 3"),
        ("installed_at", "2026-12-24T10:00:00.023682100+00:00"),
        ("paused", "true"),
    ] {
        conn.execute("INSERT INTO settings VALUES (?1, ?2)", [key, value])
            .unwrap();
    }
    drop(conn);
    let store = Store::open(&path).unwrap();
    assert_eq!(store.folders().unwrap(), [folder("/me/Downloads", "1 2 3")]);
    assert!(store.paused().unwrap());
    assert_eq!(store.setting("folder.path").unwrap(), None);
}

#[test]
fn a_folder_that_is_no_longer_watched_loses_its_schedules() {
    let mut f = Fixture::new();
    let id = f.scheduled(1);
    let other = f.scheduled(2);
    let info = FileInfo {
        path: "/elsewhere/b.txt".into(),
        ..info(2)
    };
    f.store().update_info(&other, &info).unwrap();
    let here = f.store().file(&id).unwrap().info.path;
    let both = [
        folder(here.parent().unwrap().to_str().unwrap(), "1"),
        folder("/elsewhere", "2"),
    ];
    let clock = FakeClock::new("2026-12-24T10:00:00Z".parse().unwrap());
    f.store().set_folders(&both, &clock).unwrap();
    f.store().set_folders(&both[..1], &clock).unwrap();
    assert_eq!(f.store().folders().unwrap(), &both[..1]);
    assert_eq!(f.state(&id), State::Scheduled);
    assert_eq!(f.state(&other), State::Cancelled);
}
