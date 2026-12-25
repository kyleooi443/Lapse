//! One run of Lapse: look for new files, ask about them, act on deadlines, then stop.
//! Shared by every system. Anything system-specific sits behind `Disk` and `Ask`.

use chrono::{DateTime, Local, TimeDelta, Utc};
use lapse_core::clock::Clock;
use lapse_core::file::{Event, State, TransitionError};
use lapse_core::time::Lifespan;
use lapse_storage::{Error, FileCheck, FileInfo, Store, StoredFile, Trash, TrashError};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const TRASH: &str = if cfg!(windows) {
    "Recycle Bin"
} else {
    "Trash"
};

/// A file that looks finished, directly inside a watched folder.
#[derive(Debug, Clone)]
pub struct Found {
    pub info: FileInfo,
    /// When it arrived in the folder.
    pub added_at: DateTime<Utc>,
    /// Whether it arrived after Lapse began to watch that folder. Other files are never touched.
    pub is_new: bool,
}

#[derive(Debug, Default)]
pub struct Scan {
    pub files: Vec<Found>,
    /// Something is still being written, so scan again soon.
    pub busy: bool,
}

pub trait Disk {
    fn scan(&self) -> std::io::Result<Scan>;
    /// Compares the live file with the snapshot. `Missing` if another file took its place.
    fn check(&self, info: &FileInfo) -> FileCheck;
    /// `operation` is unique and already saved.
    fn trash(&self, info: &FileInfo, operation: &str) -> Result<Option<PathBuf>, TrashError>;
    /// Moves a file out of Trash. Never replaces another file.
    fn put_back(&self, from: &Path, to: &Path) -> std::io::Result<()>;
    /// Whether `file` is directly inside a watched folder.
    fn watches(&self, file: &Path) -> bool;
}

pub struct Question<'a> {
    pub title: &'a str,
    pub detail: &'a str,
    pub file: &'a Path,
    pub choices: &'a [&'a str],
    /// The choice that Escape picks.
    pub escape: usize,
}

pub trait Ask {
    /// Returns the picked choice, or `None` if nobody answered.
    fn ask(&self, question: &Question) -> Option<usize>;
}

#[derive(Debug, Clone, Copy)]
pub enum Keep {
    For(TimeDelta),
    Until(DateTime<Utc>),
    Never,
    NotNow,
}

pub struct Engine<'a, C, D, A> {
    pub store: &'a mut Store,
    pub clock: &'a C,
    pub disk: &'a D,
    pub ask: &'a A,
    /// When off, new files wait in the window instead.
    pub ask_new: bool,
    /// Asks once more before a deadline. Off unless the user wants it.
    pub remind: bool,
    /// Adds a five-minute choice, to see the whole cycle quickly.
    pub demo: bool,
}

impl<C: Clock, D: Disk, A: Ask> Engine<'_, C, D, A> {
    /// Returns whether something is still being written, so run again soon.
    /// `asked` holds files asked about already, so an unanswered question does not come straight back.
    pub fn run(&mut self, asked: &mut HashSet<Vec<u8>>) -> Result<bool, Error> {
        self.store.reconcile(self.clock)?;
        // The window may change a file while a question about it is open. Then look again.
        let mut conflicts = 0;
        loop {
            match self.pass(asked) {
                Ok(Some(busy)) => return Ok(busy),
                Ok(None) => {}
                Err(Error::Transition(_)) if conflicts < 10 => conflicts += 1,
                Err(error) => return Err(error),
            }
        }
    }

    /// Looks at everything once. Returns whether a file is busy, or `None` to look again at once.
    fn pass(&mut self, asked: &mut HashSet<Vec<u8>>) -> Result<Option<bool>, Error> {
        let scan = self.disk.scan().map_err(Error::Io)?;
        settle_returned(self.store, self.clock, &scan)?;
        let mut acted = false;
        for file in self.store.files()? {
            acted |= self.follow(file, &scan, asked)?;
        }
        if acted {
            // The scan is out of date now: a file just moved to Trash would look new.
            return Ok(None);
        }
        let acted = self.ask_new && self.ask_about_new(&scan, asked)?;
        Ok((!acted).then_some(scan.busy))
    }

    /// Moves one tracked file along. Returns whether anything happened.
    fn follow(
        &mut self,
        mut file: StoredFile,
        scan: &Scan,
        asked: &mut HashSet<Vec<u8>>,
    ) -> Result<bool, Error> {
        let live = scan.files.iter().find(|f| same_file(&f.info, &file.info));
        if let Some(live) = live
            && live.info.path != file.info.path
            && !matches!(
                file.record.state(),
                State::Trashed | State::Missing | State::MovingToTrash
            )
        {
            // Only the path changes, so an edit is still noticed.
            file.info.path.clone_from(&live.info.path);
            self.store.update_info(&file.id, &file.info)?;
        }
        let now = self.clock.now();
        let Some(schedule) = file.record.schedule().copied() else {
            return Ok(false);
        };
        match file.record.state() {
            State::ReviewRequired => {
                if !asked.insert(file.info.resource_id.clone()) {
                    return Ok(false);
                }
                match live {
                    Some(live) => self.review(&file, &live.info),
                    None if self.disk.check(&file.info) == FileCheck::Missing => {
                        self.apply(&file, Event::WentMissing)
                    }
                    None => Ok(false),
                }
            }
            State::Scheduled if self.remind && now >= schedule.remind_at() => {
                if now < schedule.expires_at() {
                    self.remind(&file, schedule.expires_at())
                } else {
                    // The user counts on a reminder and did not get one.
                    self.apply(&file, Event::NeedsReview)
                }
            }
            State::Scheduled | State::ExpiringSoon | State::Due if now >= schedule.expires_at() => {
                self.expire(&file)
            }
            // A busy file is tried again by the next run, until it is too late.
            State::Deferred if asked.insert(file.info.resource_id.clone()) => self.expire(&file),
            _ => Ok(false),
        }
    }

    fn remind(&mut self, file: &StoredFile, expires_at: DateTime<Utc>) -> Result<bool, Error> {
        match self.disk.check(&file.info) {
            FileCheck::Missing => return self.apply(file, Event::WentMissing),
            FileCheck::Changed | FileCheck::NoAccess => {
                return self.apply(file, Event::NeedsReview);
            }
            FileCheck::Verified | FileCheck::Busy => {}
        }
        let when = expires_at.with_timezone(&Local).format("%b %-d, %-I:%M %p");
        let answer = self.ask.ask(&Question {
            title: "Keep this file longer?",
            detail: &format!("{}\nMoves to {TRASH} on {when}.", name(&file.info)),
            file: &file.info.path,
            choices: &["Keep 7 days", "Never expire", "OK"],
            escape: 2,
        });
        match answer {
            Some(0) => self.keep(&file.info, Keep::For(TimeDelta::days(7))),
            Some(1) => self.keep(&file.info, Keep::Never),
            // Ignoring it changes nothing: the file still goes on time.
            _ => self.apply(file, Event::Reminded),
        }
    }

    fn expire(&mut self, file: &StoredFile) -> Result<bool, Error> {
        let mut revision = file.record.revision();
        let state = self
            .store
            .apply(&file.id, Event::DeadlineReached, revision, self.clock)?;
        revision += 1;
        if state == State::Due {
            let operation = operation(&file.id, revision);
            let removal = self.store.remove_due(
                &file.id,
                &operation,
                revision,
                self.clock,
                |info| self.disk.check(info),
                &Remover(self.disk, &file.info, &operation),
            );
            match removal {
                Err(Error::Paused) => return Ok(false),
                other => other?,
            };
        }
        Ok(true)
    }

    fn review(&mut self, file: &StoredFile, live: &FileInfo) -> Result<bool, Error> {
        let reason = self
            .store
            .history(&file.id)?
            .pop()
            .and_then(|entry| entry.reason);
        let why = why_review(reason.as_deref(), *live != file.info);
        let answer = self.ask.ask(&Question {
            title: &format!("Move this file to {TRASH}?"),
            detail: &format!("{}\n{why}", name(live)),
            file: &live.path,
            choices: &[
                &format!("Move to {TRASH}"),
                "Keep 7 days",
                "Never expire",
                "Not now",
            ],
            escape: 3,
        });
        match answer {
            Some(0) => {
                remove_reviewed(self.store, self.clock, self.disk, file, live)?;
                Ok(true)
            }
            Some(1) => self.keep(live, Keep::For(TimeDelta::days(7))),
            Some(2) => self.keep(live, Keep::Never),
            _ => Ok(false),
        }
    }

    fn ask_about_new(&mut self, scan: &Scan, asked: &mut HashSet<Vec<u8>>) -> Result<bool, Error> {
        let tracked = self.store.files()?;
        let new: Vec<&FileInfo> = scan
            .files
            .iter()
            .filter(|f| f.is_new && !is_partial(&f.info, scan))
            .map(|f| &f.info)
            .filter(|info| !asked.contains(&info.resource_id))
            .filter(|info| {
                !tracked
                    .iter()
                    .any(|t| same_file(&t.info, info) && is_decided(t.record.state()))
            })
            .collect();
        let Some(first) = new.first() else {
            return Ok(false);
        };

        let mut options = vec![
            ("1 day", Keep::For(TimeDelta::days(1))),
            ("7 days", Keep::For(TimeDelta::days(7))),
            ("30 days", Keep::For(TimeDelta::days(30))),
            ("Never expire", Keep::Never),
            ("Not now", Keep::NotNow),
        ];
        if self.demo {
            options.insert(0, ("5 min (test)", Keep::For(TimeDelta::minutes(5))));
        }
        let choices: Vec<&str> = options.iter().map(|(label, _)| *label).collect();
        let first_name = name(first);
        let (title, detail) = if new.len() == 1 {
            (
                format!("Keep “{first_name}” for how long?"),
                format!("It moves to {TRASH} after that."),
            )
        } else {
            let more = new.len() - 1;
            (
                format!("Keep these {} files for how long?", new.len()),
                format!("{first_name} and {more} more. They move to {TRASH} after that."),
            )
        };
        let answer = self.ask.ask(&Question {
            title: &title,
            detail: &detail,
            file: &first.path,
            choices: &choices,
            escape: choices.len() - 1,
        });
        for info in new {
            asked.insert(info.resource_id.clone());
            // A file that changed while the question was open is asked about again next time.
            if let Some(choice) = answer
                && matches!(self.disk.check(info), FileCheck::Verified | FileCheck::Busy)
            {
                self.keep(info, options[choice].1)?;
            }
        }
        Ok(true)
    }

    fn keep(&mut self, info: &FileInfo, keep: Keep) -> Result<bool, Error> {
        decide(self.store, self.clock, info, keep)?;
        Ok(true)
    }

    fn apply(&mut self, file: &StoredFile, event: Event) -> Result<bool, Error> {
        let revision = file.record.revision();
        self.store.apply(&file.id, event, revision, self.clock)?;
        Ok(true)
    }
}

/// When Lapse has to run next, if anything is scheduled.
pub fn next_run(
    store: &Store,
    now: DateTime<Utc>,
    remind: bool,
) -> Result<Option<DateTime<Utc>>, Error> {
    let retry = now + TimeDelta::minutes(1);
    let times = store.files()?.into_iter().filter_map(|file| {
        let schedule = file.record.schedule()?;
        match file.record.state() {
            State::Scheduled if remind => Some(schedule.remind_at()),
            State::Scheduled | State::ExpiringSoon => Some(schedule.expires_at()),
            State::Due | State::Deferred => Some(retry),
            _ => None,
        }
    });
    Ok(times.min())
}

/// Saves what the user decided about the file they were shown.
pub(crate) fn decide(
    store: &mut Store,
    clock: &impl Clock,
    info: &FileInfo,
    keep: Keep,
) -> Result<(), Error> {
    let known = store
        .files()?
        .into_iter()
        .find(|f| same_file(&f.info, info) && !is_gone(f.record.state()));
    let id = match known {
        Some(file) => file.id,
        None => store.add_file(info, clock).map_err(|e| match e {
            // The window and a popup decided at the same moment.
            Error::AlreadyTracked => TransitionError::StaleRevision.into(),
            other => other,
        })?,
    };
    let mut file = store.file(&id)?;
    if file.record.state() == State::Detected {
        store.apply(&id, Event::Ready, file.record.revision(), clock)?;
        file = store.file(&id)?;
    }
    let revision = file.record.revision();
    let until = match keep {
        Keep::Never => return store.apply(&id, Event::Protect, revision, clock).map(drop),
        Keep::NotNow => return store.apply(&id, Event::Ignore, revision, clock).map(drop),
        Keep::For(time) => clock.now() + time,
        Keep::Until(until) => until,
    };
    store
        .schedule(&id, Lifespan::Until(until), info, revision, clock)
        .map(drop)
}

/// Moves a file to Trash after the user approved it under review.
pub(crate) fn remove_reviewed(
    store: &mut Store,
    clock: &impl Clock,
    disk: &impl Disk,
    file: &StoredFile,
    live: &FileInfo,
) -> Result<State, Error> {
    let revision = file.record.revision();
    // Checked first: a refused removal must not make an edited file look unchanged.
    let mut trial = store.file(&file.id)?.record;
    trial.apply(Event::ConfirmRemoval, revision, clock)?;
    // The user saw this version of the file, so that is the one to remove.
    store.update_info(&file.id, live)?;
    let operation = operation(&file.id, revision);
    store.remove_confirmed(
        &file.id,
        &operation,
        revision,
        clock,
        |info| disk.check(info),
        &Remover(disk, live, &operation),
    )
}

/// A file that left Trash is known, not new. Its old deadline stays cancelled.
pub(crate) fn settle_returned(
    store: &mut Store,
    clock: &impl Clock,
    scan: &Scan,
) -> Result<(), Error> {
    let files = store.files()?;
    for live in &scan.files {
        let mut same = files.iter().filter(|f| same_file(&f.info, &live.info));
        // Records are in order, so the last one is the latest trip to Trash.
        if let Some(last) = same.next_back()
            && last.record.state() == State::Trashed
        {
            store.apply(&last.id, Event::Restore, last.record.revision(), clock)?;
            store.update_info(&last.id, &live.info)?;
        }
    }
    Ok(())
}

/// Why a file waits for the user, as a sentence.
pub(crate) fn why_review(reason: Option<&str>, changed: bool) -> &'static str {
    match reason {
        _ if changed => "It changed after you chose.",
        Some("missed_deadline") => "Its time passed while Lapse could not run.",
        Some("interrupted") => "Lapse was interrupted while moving it.",
        _ => "Lapse was not sure, so it did nothing.",
    }
}

/// Fits the storage trait to one removal.
struct Remover<'a, D>(&'a D, &'a FileInfo, &'a str);

impl<D: Disk> Trash for Remover<'_, D> {
    fn move_to_trash(&self, _: &Path) -> Result<Option<PathBuf>, TrashError> {
        self.0.trash(self.1, self.2)
    }
}

fn operation(id: &str, revision: u64) -> String {
    format!("{id}-{revision}")
}

pub(crate) fn same_file(a: &FileInfo, b: &FileInfo) -> bool {
    a.volume_id == b.volume_id && a.resource_id == b.resource_id
}

pub(crate) fn is_gone(state: State) -> bool {
    matches!(state, State::Trashed | State::Missing)
}

/// Whether the user already answered for this file.
pub(crate) fn is_decided(state: State) -> bool {
    !is_gone(state) && !matches!(state, State::Detected | State::Pending)
}

/// Whether a browser is still downloading this file.
pub(crate) fn is_partial(info: &FileInfo, scan: &Scan) -> bool {
    const ENDINGS: [&str; 6] = [
        "crdownload",
        "part",
        "partial",
        "download",
        "opdownload",
        "tmp",
    ];
    let ending = |path: &Path| {
        path.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| ENDINGS.contains(&e.to_ascii_lowercase().as_str()))
    };
    // Firefox reserves the final name with an empty file beside `name.part`.
    let has_partner = || {
        scan.files
            .iter()
            .any(|f| ending(&f.info.path) && f.info.path.with_extension("") == info.path)
    };
    info.size_bytes == 0 || ending(&info.path) || has_partner()
}

/// The file name, shortened in the middle so its ending stays visible.
fn name(info: &FileInfo) -> String {
    const MAX: usize = 44;
    let name = info.path.file_name().unwrap_or_default().to_string_lossy();
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= MAX {
        return name.into_owned();
    }
    let half = (MAX - 1) / 2;
    let start: String = chars[..half].iter().collect();
    let end: String = chars[chars.len() - half..].iter().collect();
    format!("{start}…{end}")
}

#[cfg(test)]
pub(crate) mod tests;
