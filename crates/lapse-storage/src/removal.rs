use crate::store::{Error, FileInfo, Store, on_unique, record};
use lapse_core::clock::Clock;
use lapse_core::file::{Event, State};
use lapse_core::time::DueCheck;
use rusqlite::params;
use std::path::{Path, PathBuf};

/// Moves a file to the system Trash. Implementations must never delete permanently.
pub trait Trash {
    /// Returns where the file ended up, if the system says.
    fn move_to_trash(&self, path: &Path) -> Result<Option<PathBuf>, TrashError>;
}

/// The text is a short reason code for history. Leave out paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrashError {
    /// The file is certainly still in place.
    NotMoved(&'static str),
    /// The file may have moved, or another item did. `location` is where to look, if known.
    Uncertain {
        reason: &'static str,
        location: Option<PathBuf>,
    },
}

/// What the platform found when it compared the live file with the stored `FileInfo`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileCheck {
    Verified,
    Busy,
    Missing,
    Changed,
    NoAccess,
}

impl FileCheck {
    fn reason(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Busy => "busy",
            Self::Missing => "missing",
            Self::Changed => "changed",
            Self::NoAccess => "no_access",
        }
    }
}

impl Store {
    /// Removes a due file. Fails with `Error::Paused` while automation is paused.
    pub fn remove_due(
        &mut self,
        id: &str,
        operation_id: &str,
        expected_revision: u64,
        clock: &impl Clock,
        check: impl Fn(&FileInfo) -> FileCheck,
        trash: &impl Trash,
    ) -> Result<State, Error> {
        if self.paused()? {
            return Err(Error::Paused);
        }
        let file = self.file(id)?;
        let mut trial = file.record.clone();
        trial.apply(Event::BeginRemoval, expected_revision, clock)?;

        let found = check(&file.info);
        let event = match found {
            FileCheck::Verified => {
                let intent = Event::BeginRemoval;
                return self.remove(
                    id,
                    intent,
                    operation_id,
                    expected_revision,
                    clock,
                    check,
                    trash,
                );
            }
            FileCheck::Busy => Event::Defer,
            FileCheck::Missing => Event::WentMissing,
            FileCheck::Changed | FileCheck::NoAccess => Event::NeedsReview,
        };
        let tx = self.write()?;
        let state = record(
            &tx,
            id,
            event,
            expected_revision,
            clock,
            Some(found.reason()),
        )?;
        tx.commit()?;
        Ok(state)
    }

    /// Removes a file under review after the user approved it. Works while paused.
    /// A file that fails `check` stays under review.
    pub fn remove_confirmed(
        &mut self,
        id: &str,
        operation_id: &str,
        expected_revision: u64,
        clock: &impl Clock,
        check: impl Fn(&FileInfo) -> FileCheck,
        trash: &impl Trash,
    ) -> Result<State, Error> {
        let intent = Event::ConfirmRemoval;
        self.remove(
            id,
            intent,
            operation_id,
            expected_revision,
            clock,
            check,
            trash,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn remove(
        &mut self,
        id: &str,
        intent: Event,
        operation_id: &str,
        expected_revision: u64,
        clock: &impl Clock,
        check: impl Fn(&FileInfo) -> FileCheck,
        trash: &impl Trash,
    ) -> Result<State, Error> {
        let info = self.file(id)?.info;
        let tx = self.write()?;
        record(&tx, id, intent, expected_revision, clock, None)?;
        tx.execute(
            "UPDATE events SET operation_id = ?1 WHERE id = last_insert_rowid()",
            [operation_id],
        )
        .map_err(|e| on_unique(e, Error::DuplicateOperation))?;
        tx.commit()?;

        // Checked after the intent is on disk, so nothing slow sits between check and move.
        let found = check(&info);
        let outcome = if found == FileCheck::Verified {
            trash.move_to_trash(&info.path)
        } else {
            Err(TrashError::NotMoved(found.reason()))
        };
        let (event, result, reason, trash_path) = match outcome {
            Ok(path) => (Event::TrashSucceeded, "trashed", None, path),
            Err(TrashError::NotMoved(reason)) if found == FileCheck::Verified => {
                (Event::TrashFailed, "not_moved", Some(reason), None)
            }
            Err(TrashError::NotMoved(reason)) => {
                (Event::NeedsReview, "not_moved", Some(reason), None)
            }
            Err(TrashError::Uncertain { reason, location }) => {
                (Event::NeedsReview, "unknown", Some(reason), location)
            }
        };
        let tx = self.write()?;
        let state = record(&tx, id, event, expected_revision + 1, clock, reason)?;
        tx.execute(
            "UPDATE events SET result = ?2, trash_path = ?3 WHERE operation_id = ?1",
            params![
                operation_id,
                result,
                trash_path.as_deref().and_then(Path::to_str)
            ],
        )?;
        tx.commit()?;
        Ok(state)
    }

    /// Run at startup and after wake, before any removal. Interrupted removals and missed
    /// deadlines go to review. Returns the ids of the files moved to review.
    pub fn reconcile(&mut self, clock: &impl Clock) -> Result<Vec<String>, Error> {
        let files = self.files()?;
        let tx = self.write()?;
        let mut reviewed = Vec::new();
        for file in files {
            let (event, reason) = match (file.record.state(), file.record.schedule()) {
                (State::MovingToTrash, _) => {
                    tx.execute(
                        "UPDATE events SET result = 'unknown'
                         WHERE file_id = ?1 AND operation_id IS NOT NULL AND result IS NULL",
                        [&file.id],
                    )?;
                    (Event::NeedsReview, "interrupted")
                }
                (State::ReviewRequired, _) | (_, None) => continue,
                (_, Some(schedule)) => match schedule.check_due(clock.now()) {
                    DueCheck::NeedsReview => (Event::DeadlineReached, "missed_deadline"),
                    DueCheck::NotDue | DueCheck::OnTime => continue,
                },
            };
            record(
                &tx,
                &file.id,
                event,
                file.record.revision(),
                clock,
                Some(reason),
            )?;
            reviewed.push(file.id);
        }
        tx.commit()?;
        Ok(reviewed)
    }
}
