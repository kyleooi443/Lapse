use super::*;
use lapse_core::clock::FakeClock;
use std::cell::{Cell, RefCell};
use tempfile::TempDir;

#[derive(Default)]
pub(crate) struct FakeDisk {
    pub files: RefCell<Vec<Found>>,
    busy_scans: Cell<u32>,
    in_use: Cell<bool>,
    pub trashed: RefCell<Vec<Found>>,
    /// macOS may refuse to let an app take files out of Trash.
    pub trash_is_open: Cell<bool>,
}

impl Disk for FakeDisk {
    fn scan(&self) -> std::io::Result<Scan> {
        let busy = self.busy_scans.get() > 0;
        self.busy_scans.set(self.busy_scans.get().saturating_sub(1));
        let files = if busy {
            vec![]
        } else {
            self.files.borrow().clone()
        };
        Ok(Scan { files, busy })
    }

    fn check(&self, info: &FileInfo) -> FileCheck {
        match self
            .files
            .borrow()
            .iter()
            .find(|f| f.info.path == info.path)
        {
            Some(f) if !same_file(&f.info, info) => FileCheck::Missing,
            Some(f) if f.info != *info => FileCheck::Changed,
            Some(_) if self.in_use.get() => FileCheck::Busy,
            Some(_) => FileCheck::Verified,
            None => FileCheck::Missing,
        }
    }

    fn trash(&self, info: &FileInfo, _: &str) -> Result<Option<PathBuf>, TrashError> {
        let mut files = self.files.borrow_mut();
        let at = files.iter().position(|f| same_file(&f.info, info)).unwrap();
        self.trashed.borrow_mut().push(files.remove(at));
        Ok(Some(
            Path::new("/trash").join(info.path.file_name().unwrap()),
        ))
    }

    fn put_back(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        if !self.trash_is_open.get() {
            return Err(std::io::ErrorKind::PermissionDenied.into());
        }
        let found = self.trashed.borrow_mut().pop().unwrap();
        assert_eq!((from.file_name(), &*found.info.path), (to.file_name(), to));
        self.files.borrow_mut().push(found);
        Ok(())
    }

    fn wait(&self, _: Duration) {}
}

/// Answers questions from a list of labels. An unexpected question fails the test.
const REMOVE: &str = if cfg!(windows) {
    "Move to Recycle Bin"
} else {
    "Move to Trash"
};

#[derive(Default)]
struct Script {
    answers: RefCell<Vec<Option<&'static str>>>,
    seen: RefCell<Vec<String>>,
}

impl Ask for Script {
    fn ask(&self, q: &Question) -> Option<usize> {
        self.seen
            .borrow_mut()
            .push(format!("{} {}", q.title, q.detail));
        assert!(
            !self.answers.borrow().is_empty(),
            "unexpected: {} {}",
            q.title,
            q.detail
        );
        let label = self.answers.borrow_mut().remove(0)?;
        Some(q.choices.iter().position(|c| *c == label).unwrap())
    }
}

struct Fixture {
    _dir: TempDir,
    store: Store,
    clock: FakeClock,
    disk: FakeDisk,
    script: Script,
    installed_at: DateTime<Utc>,
    ask_new: bool,
    remind: bool,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let now = "2026-12-24T10:00:00Z".parse().unwrap();
        Self {
            store: Store::open(&dir.path().join("lapse.db")).unwrap(),
            _dir: dir,
            clock: FakeClock::new(now),
            disk: FakeDisk::default(),
            script: Script::default(),
            installed_at: now,
            ask_new: true,
            remind: true,
        }
    }

    fn download(&self, id: u8, name: &str) {
        self.clock.advance(TimeDelta::seconds(1));
        let info = FileInfo {
            path: Path::new("/downloads").join(name),
            platform_reference: vec![],
            volume_id: vec![1],
            resource_id: vec![id],
            size_bytes: 10,
            modified_at_ns: 1,
        };
        let added_at = self.clock.now();
        self.disk.files.borrow_mut().push(Found { info, added_at });
    }

    /// One start of Lapse. Every scripted answer must be used.
    fn run(&mut self, answers: &[Option<&'static str>]) -> Option<DateTime<Utc>> {
        self.script.answers.replace(answers.to_vec());
        let next = Engine {
            store: &mut self.store,
            clock: &self.clock,
            disk: &self.disk,
            ask: &self.script,
            installed_at: self.installed_at,
            ask_new: self.ask_new,
            remind: self.remind,
            demo: false,
        }
        .run()
        .unwrap();
        assert!(
            self.script.answers.borrow().is_empty(),
            "a question was not asked"
        );
        next
    }

    fn states(&self) -> Vec<State> {
        let files = self.store.files().unwrap();
        files.iter().map(|f| f.record.state()).collect()
    }

    fn trashed(&self) -> usize {
        self.disk.trashed.borrow().len()
    }
}

#[test]
fn window_change_during_a_question_wins() {
    struct Meanwhile<'a>(&'a Path, &'a FakeClock);
    impl Ask for Meanwhile<'_> {
        fn ask(&self, q: &Question) -> Option<usize> {
            assert_eq!(q.title, "Keep this file longer?");
            let mut window = Store::open(self.0).unwrap();
            let file = window.files().unwrap().remove(0);
            let revision = file.record.revision();
            window
                .apply(&file.id, Event::Protect, revision, self.1)
                .unwrap();
            Some(0)
        }
    }
    let mut f = Fixture::new();
    f.download(1, "a.png");
    let remind = f.run(&[Some("7 days")]).unwrap();
    f.clock.set(remind);
    let next = Engine {
        store: &mut f.store,
        clock: &f.clock,
        disk: &f.disk,
        ask: &Meanwhile(&f._dir.path().join("lapse.db"), &f.clock),
        installed_at: f.installed_at,
        ask_new: true,
        remind: true,
        demo: false,
    }
    .run()
    .unwrap();
    assert_eq!((next, f.states()), (None, vec![State::Protected]));
}

#[test]
fn asking_can_be_turned_off() {
    let mut f = Fixture::new();
    f.ask_new = false;
    f.download(1, "a.png");
    assert_eq!(f.run(&[]), None);
    f.ask_new = true;
    f.run(&[Some("Not now")]);
}

#[test]
fn file_taken_out_of_trash_is_not_new() {
    let mut f = Fixture::new();
    f.download(1, "a.png");
    let remind = f.run(&[Some("7 days")]).unwrap();
    f.clock.set(remind);
    let expires = f.run(&[Some("OK")]).unwrap();
    f.clock.set(expires);
    f.run(&[]);
    let mut back = f.disk.trashed.borrow_mut().pop().unwrap();
    back.added_at = f.clock.now();
    f.disk.files.borrow_mut().push(back);
    assert_eq!(f.run(&[]), None);
    assert_eq!(f.states(), [State::Restored]);
}

#[test]
fn picked_time_leads_to_reminder_then_trash() {
    let mut f = Fixture::new();
    f.download(1, "a.png");
    let start = f.clock.now();
    let remind = f.run(&[Some("7 days")]).unwrap();
    assert_eq!(remind - start, TimeDelta::days(6));

    f.clock.set(remind);
    let expire = f.run(&[Some("OK")]).unwrap();
    assert_eq!(expire - start, TimeDelta::days(7));
    assert_eq!(f.trashed(), 0);

    f.clock.set(expire);
    assert_eq!(f.run(&[]), None);
    assert_eq!((f.trashed(), f.states()), (1, vec![State::Trashed]));
}

#[test]
fn without_reminders_a_file_goes_to_trash_on_time_and_unasked() {
    let mut f = Fixture::new();
    f.remind = false;
    f.download(1, "a.png");
    let start = f.clock.now();
    let expire = f.run(&[Some("1 day")]).unwrap();
    assert_eq!(expire - start, TimeDelta::days(1));

    // Another download starts Lapse after the time a reminder would have had.
    f.clock.set(expire - TimeDelta::minutes(1));
    assert_eq!(f.run(&[]), Some(expire));
    f.clock.set(expire);
    assert_eq!(f.run(&[]), None);
    assert_eq!((f.trashed(), f.states()), (1, vec![State::Trashed]));
}

#[test]
fn ignored_reminder_does_not_stop_the_deadline() {
    struct Ignored<'a>(&'a FakeClock, DateTime<Utc>);
    impl Ask for Ignored<'_> {
        fn ask(&self, q: &Question) -> Option<usize> {
            assert_eq!(q.title, "Keep this file longer?");
            self.0.set(self.1);
            None
        }
    }
    let mut f = Fixture::new();
    f.download(1, "a.png");
    let remind = f.run(&[Some("1 day")]).unwrap();
    f.clock.set(remind);
    // The popup closes by itself just after the deadline.
    let closes = remind + TimeDelta::hours(2) + TimeDelta::seconds(23);
    Engine {
        store: &mut f.store,
        clock: &f.clock,
        disk: &f.disk,
        ask: &Ignored(&f.clock, closes),
        installed_at: f.installed_at,
        ask_new: true,
        remind: true,
        demo: false,
    }
    .run()
    .unwrap();
    assert_eq!((f.trashed(), f.states()), (1, vec![State::Trashed]));
}

#[test]
fn with_reminders_on_a_missed_reminder_asks_first() {
    let mut f = Fixture::new();
    f.download(1, "a.png");
    let remind = f.run(&[Some("1 day")]).unwrap();
    // The computer woke up right at the deadline.
    f.clock.set(remind + TimeDelta::hours(2));
    f.run(&[Some("Not now")]);
    assert_eq!((f.trashed(), f.states()), (0, vec![State::ReviewRequired]));
}

#[test]
fn files_from_before_install_are_never_asked_about() {
    let mut f = Fixture::new();
    f.download(1, "old.png");
    f.installed_at = f.clock.now();
    assert_eq!(f.run(&[]), None);
    assert!(f.states().is_empty());
}

#[test]
fn not_now_and_never_expire_are_final() {
    for (answer, state) in [
        ("Not now", State::Ignored),
        ("Never expire", State::Protected),
    ] {
        let mut f = Fixture::new();
        f.download(1, "a.png");
        assert_eq!(f.run(&[Some(answer)]), None);
        f.clock.advance(TimeDelta::days(400));
        assert_eq!(f.run(&[]), None);
        assert_eq!((f.trashed(), f.states()), (0, vec![state]));
    }
}

#[test]
fn unanswered_question_schedules_nothing_and_returns_next_time() {
    let mut f = Fixture::new();
    f.download(1, "a.png");
    assert_eq!(f.run(&[None]), None);
    assert!(f.states().is_empty());
    f.run(&[Some("1 day")]);
    assert_eq!(f.states(), [State::Scheduled]);
}

#[test]
fn several_new_files_get_one_question() {
    let mut f = Fixture::new();
    f.download(1, "a.png");
    f.download(2, "b.png");
    f.run(&[Some("1 day")]);
    assert_eq!(f.states(), [State::Scheduled, State::Scheduled]);
    assert!(f.script.seen.borrow()[0].contains("these 2 files"));
}

#[test]
fn unfinished_downloads_are_not_asked_about() {
    let mut f = Fixture::new();
    f.download(1, "a.zip.crdownload");
    f.download(2, "b.zip");
    f.download(3, "b.zip.part");
    f.download(4, "empty.txt");
    f.disk.files.borrow_mut()[3].info.size_bytes = 0;
    f.run(&[]);
    // The browser renames the finished file.
    f.disk.files.borrow_mut()[0].info.path = "/downloads/a.zip".into();
    f.run(&[Some("1 day")]);
    assert!(f.script.seen.borrow()[0].contains("a.zip"));
}

#[test]
fn waits_while_a_file_is_still_being_written() {
    let mut f = Fixture::new();
    f.download(1, "a.png");
    f.disk.busy_scans.set(3);
    f.run(&[Some("1 day")]);
    assert_eq!(f.states(), [State::Scheduled]);
}

#[test]
fn missed_deadline_asks_first() {
    let mut f = Fixture::new();
    f.download(1, "a.png");
    f.run(&[Some("1 day")]);
    f.clock.advance(TimeDelta::days(3));
    f.run(&[Some("Not now")]);
    assert_eq!((f.trashed(), f.states()), (0, vec![State::ReviewRequired]));
    f.run(&[Some(REMOVE)]);
    assert_eq!((f.trashed(), f.states()), (1, vec![State::Trashed]));
}

#[test]
fn edited_file_asks_first_and_then_removes_the_reviewed_version() {
    let mut f = Fixture::new();
    f.download(1, "a.png");
    let remind = f.run(&[Some("7 days")]).unwrap();
    f.clock.set(remind);
    let expire = f.run(&[Some("OK")]).unwrap();
    f.disk.files.borrow_mut()[0].info.size_bytes = 99;
    f.clock.set(expire);
    f.run(&[None]);
    assert_eq!((f.trashed(), f.states()), (0, vec![State::ReviewRequired]));
    f.run(&[Some(REMOVE)]);
    assert_eq!(f.trashed(), 1);
}

#[test]
fn renamed_file_keeps_its_deadline() {
    let mut f = Fixture::new();
    f.download(1, "a.png");
    let remind = f.run(&[Some("7 days")]).unwrap();
    f.disk.files.borrow_mut()[0].info.path = "/downloads/b.png".into();
    f.clock.set(remind);
    let expire = f.run(&[Some("OK")]).unwrap();
    f.clock.set(expire);
    f.run(&[]);
    assert_eq!(
        f.disk.trashed.borrow()[0].info.path,
        Path::new("/downloads/b.png")
    );
}

#[test]
fn replacement_with_the_same_name_is_left_alone() {
    let mut f = Fixture::new();
    f.download(1, "a.png");
    let remind = f.run(&[Some("7 days")]).unwrap();
    f.disk.files.borrow_mut().clear();
    f.download(2, "a.png");
    f.clock.set(remind);
    f.run(&[Some("Never expire")]);
    f.clock.advance(TimeDelta::days(30));
    f.run(&[]);
    assert_eq!(
        (f.trashed(), f.states()),
        (0, vec![State::Missing, State::Protected])
    );
}

#[test]
fn reminder_can_extend_or_protect() {
    let mut f = Fixture::new();
    f.download(1, "a.png");
    let remind = f.run(&[Some("1 day")]).unwrap();
    f.clock.set(remind);
    let next = f.run(&[Some("Keep 7 days")]).unwrap();
    assert_eq!(next - remind, TimeDelta::days(6));
    f.clock.set(next);
    assert_eq!(f.run(&[Some("Never expire")]), None);
    assert_eq!(f.states(), [State::Protected]);
}

#[test]
fn file_in_use_is_retried_then_reviewed() {
    let mut f = Fixture::new();
    f.download(1, "a.png");
    let remind = f.run(&[Some("1 day")]).unwrap();
    f.clock.set(remind);
    let expire = f.run(&[Some("OK")]).unwrap();
    f.clock.set(expire);
    f.disk.in_use.set(true);
    let retry = f.run(&[]).unwrap();
    assert_eq!(retry - expire, TimeDelta::minutes(1));
    f.clock.advance(TimeDelta::minutes(10));
    f.run(&[None]);
    assert_eq!((f.trashed(), f.states()), (0, vec![State::ReviewRequired]));
}

#[test]
fn pause_stops_removal() {
    let mut f = Fixture::new();
    f.download(1, "a.png");
    let remind = f.run(&[Some("1 day")]).unwrap();
    f.clock.set(remind);
    let expire = f.run(&[Some("OK")]).unwrap();
    f.store.set_paused(true).unwrap();
    f.clock.set(expire);
    f.run(&[]);
    assert_eq!(f.trashed(), 0);
}

#[test]
fn long_names_keep_their_ending() {
    let f = Fixture::new();
    f.download(1, &format!("{}.pdf", "x".repeat(200)));
    let short = name(&f.disk.files.borrow()[0].info);
    assert!(short.chars().count() <= 44 && short.ends_with(".pdf"));
}
