//! What the app window can see and change. Shared by every system.
//! The window sends ids and choices only. It never names a path.

use crate::engine::{
    Disk, Found, Keep, decide, is_decided, is_gone, is_partial, remove_reviewed, settle_returned,
    why_review,
};
use chrono::{DateTime, Utc};
use lapse_core::clock::Clock;
use lapse_core::file::{Event, State};
use lapse_storage::{Error, FileCheck, FileEvent, FileInfo, Store, StoredFile};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// The newest history entries that the window shows.
const HISTORY: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum View {
    New,
    Review,
    Scheduled,
    Protected,
    Untracked,
    Trashed,
    Missing,
    /// In a folder that Lapse does not watch any more.
    Unwatched,
}

/// Times are milliseconds since 1970 UTC, as JavaScript uses them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub name: String,
    pub folder: String,
    pub bytes: u64,
    pub added_at: i64,
    pub state: View,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scheduled_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    pub file_id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub files: Vec<Item>,
    pub history: Vec<Entry>,
    pub paused: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Keep,
    Protect,
    Unprotect,
    Dismiss,
    Cancel,
    Trash,
    Restore,
}

/// What a file was before an action, for Undo.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Before {
    pub id: String,
    pub state: View,
    pub expires_at: Option<i64>,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    /// Files that changed. The others were left alone.
    pub changed: Vec<String>,
    /// Only the system's own file manager may take this file out of Trash.
    pub locked_in_trash: Option<PathBuf>,
}

pub struct Desk<'a, C, D> {
    pub store: &'a mut Store,
    pub clock: &'a C,
    pub disk: &'a D,
}

/// A file on disk, in the database, or both.
struct Known {
    id: String,
    live: Option<Found>,
    stored: Option<StoredFile>,
}

impl<C: Clock, D: Disk> Desk<'_, C, D> {
    pub fn snapshot(&mut self) -> Result<Snapshot, Error> {
        let known = self.look()?;
        let mut events: HashMap<String, Vec<FileEvent>> = HashMap::new();
        let all = self.store.events()?;
        for event in &all {
            let of_file = events.entry(event.file_id.clone()).or_default();
            of_file.push(event.clone());
        }
        let files: Vec<Item> = known
            .iter()
            .map(|file| {
                let stored = file.stored.as_ref().and_then(|s| events.get(&s.id));
                self.item(file, stored.map_or(&[], Vec::as_slice))
            })
            .collect();

        let mut names = HashMap::new();
        for (file, item) in known.iter().zip(&files) {
            if let Some(stored) = &file.stored {
                names.insert(stored.id.as_str(), item);
            }
        }
        let history = all.iter().enumerate().rev().filter_map(|(index, event)| {
            let file = names.get(event.file_id.as_str())?;
            let reason = event.reason.as_deref();
            Some(Entry {
                id: format!("e{index}"),
                file_id: file.id.clone(),
                name: file.name.clone(),
                kind: entry_kind(event)?,
                at: event.occurred_at.timestamp_millis(),
                reason: (event.state == State::ReviewRequired)
                    .then(|| why_review(reason, reason == Some("changed"))),
                expires_at: event
                    .expires_at
                    .filter(|_| event.event == "schedule")
                    .map(|at| at.timestamp_millis()),
            })
        });
        let history = history.take(HISTORY).collect();
        Ok(Snapshot {
            files,
            history,
            paused: self.store.paused()?,
        })
    }

    /// Applies one choice to each file it fits. `until` is for `Keep`.
    pub fn act(
        &mut self,
        action: Action,
        ids: &[String],
        until: Option<DateTime<Utc>>,
    ) -> Result<Outcome, Error> {
        let mut outcome = Outcome::default();
        for file in self.look()? {
            if !ids.contains(&file.id) {
                continue;
            }
            let done = match (action, &file.live, &file.stored) {
                (Action::Keep, Some(Found { info: live, .. }), _) => {
                    let Some(until) = until else { continue };
                    decide(self.store, self.clock, live, Keep::Until(until)).map(|()| true)
                }
                (Action::Protect, Some(Found { info: live, .. }), _) => {
                    decide(self.store, self.clock, live, Keep::Never).map(|()| true)
                }
                (Action::Dismiss, Some(Found { info: live, .. }), _) => {
                    decide(self.store, self.clock, live, Keep::NotNow).map(|()| true)
                }
                (Action::Cancel, _, Some(stored)) => self.apply(stored, Event::Cancel),
                (Action::Unprotect, _, Some(stored)) => self.apply(stored, Event::Unprotect),
                (Action::Trash, Some(Found { info: live, .. }), Some(stored)) => {
                    remove_reviewed(self.store, self.clock, self.disk, stored, live)
                        .map(|state| state == State::Trashed)
                }
                (Action::Restore, _, Some(stored)) => self.restore(stored, &mut outcome),
                _ => Ok(false),
            };
            if settled(done)? {
                outcome.changed.push(file.id);
            }
        }
        Ok(outcome)
    }

    /// Takes back a choice. Files that cannot go back stay as they are.
    pub fn undo(&mut self, before: &[Before]) -> Result<Outcome, Error> {
        let mut outcome = Outcome::default();
        for file in self.look()? {
            let Some(target) = before.iter().find(|b| b.id == file.id) else {
                continue;
            };
            if settled(self.take_back(&file, target))? {
                outcome.changed.push(file.id);
            }
        }
        Ok(outcome)
    }

    fn take_back(&mut self, file: &Known, target: &Before) -> Result<bool, Error> {
        let (Some(Found { info: live, .. }), Some(stored)) = (&file.live, &file.stored) else {
            return Ok(false);
        };
        let reopen = match stored.record.state() {
            State::Protected => Some(Event::Unprotect),
            State::Pending => None,
            _ => Some(Event::Reopen),
        };
        let keep = match target.state {
            View::New => return reopen.map_or(Ok(true), |event| self.apply(stored, event)),
            View::Protected => Keep::Never,
            View::Untracked => Keep::NotNow,
            View::Scheduled => match target.expires_at.and_then(DateTime::from_timestamp_millis) {
                Some(until) if until > self.clock.now() => Keep::Until(until),
                _ => return Ok(false),
            },
            View::Review | View::Trashed | View::Missing | View::Unwatched => {
                return Ok(false);
            }
        };
        if let Some(event) = reopen {
            self.apply(stored, event)?;
        }
        decide(self.store, self.clock, live, keep)?;
        Ok(true)
    }

    fn restore(&mut self, stored: &StoredFile, outcome: &mut Outcome) -> Result<bool, Error> {
        if stored.record.state() != State::Trashed {
            return Ok(false);
        }
        let events = self.store.history(&stored.id)?;
        let Some(from) = events.into_iter().rev().find_map(|e| e.trash_path) else {
            return Ok(false);
        };
        match self.disk.put_back(&from, &stored.info.path) {
            // Seeing the file in its folder again is what marks it as restored.
            Ok(()) if self.disk.watches(&stored.info.path) => {
                self.look()?;
                Ok(true)
            }
            // Nobody looks into that folder any more.
            Ok(()) => self.apply(stored, Event::Restore),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                outcome.locked_in_trash = Some(from);
                Ok(false)
            }
            Err(_) => Ok(false),
        }
    }

    fn apply(&mut self, stored: &StoredFile, event: Event) -> Result<bool, Error> {
        let revision = stored.record.revision();
        self.store
            .apply(&stored.id, event, revision, self.clock)
            .map(|_| true)
    }

    /// Matches the files on disk with the records.
    fn look(&mut self) -> Result<Vec<Known>, Error> {
        let scan = self.disk.scan().map_err(Error::Io)?;
        settle_returned(self.store, self.clock, &scan)?;
        let mut known = Vec::new();
        let mut live: HashMap<(Vec<u8>, Vec<u8>), _> = scan
            .files
            .iter()
            .filter(|f| !is_partial(&f.info, &scan) || !f.is_new)
            .map(|f| (key(&f.info), f))
            .collect();
        for mut stored in self.store.files()? {
            let gone = is_gone(stored.record.state());
            let found = if gone {
                None
            } else {
                live.remove(&key(&stored.info))
            };
            if let Some(found) = found
                && found.info.path != stored.info.path
            {
                stored.info.path.clone_from(&found.info.path);
                self.store.update_info(&stored.id, &stored.info)?;
            }
            known.push(Known {
                id: if gone {
                    stored.id.clone()
                } else {
                    file_id(&stored.info)
                },
                live: found.cloned(),
                stored: Some(stored),
            });
        }
        // The same order every time, so the window only redraws for a real change.
        let mut rest: Vec<_> = live.into_values().collect();
        rest.sort_by(|a, b| a.info.path.cmp(&b.info.path));
        known.extend(rest.into_iter().map(|f| Known {
            id: file_id(&f.info),
            live: Some(f.clone()),
            stored: None,
        }));
        Ok(known)
    }

    fn item(&self, file: &Known, events: &[FileEvent]) -> Item {
        let stored = file.stored.as_ref();
        let info = match (&file.live, stored) {
            (Some(live), _) => &live.info,
            (None, Some(stored)) => &stored.info,
            (None, None) => unreachable!("a file is on disk or has a record"),
        };
        let added_at = match (&file.live, events.first()) {
            (Some(live), _) => live.added_at,
            (None, Some(first)) => first.occurred_at,
            (None, None) => self.clock.now(),
        };
        let state = self.view(file);
        let schedule = stored
            .and_then(|s| s.record.schedule())
            .filter(|_| state != View::Missing);
        let scheduled_at = events.iter().rev().find(|e| e.event == "schedule");
        let reason = events.last().and_then(|e| e.reason.as_deref());
        let changed = matches!((&file.live, stored), (Some(l), Some(s)) if l.info != s.info);
        Item {
            id: file.id.clone(),
            name: text(info.path.file_name()),
            folder: text(info.path.parent().and_then(|p| p.file_name())),
            bytes: info.size_bytes,
            added_at: added_at.timestamp_millis(),
            state,
            reason: (state == View::Review)
                .then(|| why_review(reason, changed || reason == Some("changed"))),
            scheduled_at: schedule
                .and(scheduled_at)
                .map(|e| e.occurred_at.timestamp_millis()),
            expires_at: schedule.map(|s| s.expires_at().timestamp_millis()),
        }
    }

    fn view(&self, file: &Known) -> View {
        let Some(stored) = &file.stored else {
            let is_new = file.live.as_ref().is_some_and(|f| f.is_new);
            return if is_new { View::New } else { View::Untracked };
        };
        let state = stored.record.state();
        if state == State::Trashed {
            return View::Trashed;
        }
        if file.live.is_none() && !self.disk.watches(&stored.info.path) {
            return View::Unwatched;
        }
        if file.live.is_none()
            && (is_gone(state) || self.disk.check(&stored.info) == FileCheck::Missing)
        {
            return View::Missing;
        }
        match state {
            State::ReviewRequired => View::Review,
            State::Protected => View::Protected,
            State::Scheduled
            | State::ExpiringSoon
            | State::Due
            | State::Deferred
            | State::MovingToTrash => View::Scheduled,
            _ if !is_decided(state) => View::New,
            _ => View::Untracked,
        }
    }
}

/// The history entry for an event. `None` for steps that mean nothing to the user.
fn entry_kind(event: &FileEvent) -> Option<&'static str> {
    if event.state == State::ReviewRequired {
        return Some("review");
    }
    Some(match event.event.as_str() {
        "schedule" => "scheduled",
        "protect" => "protected",
        "unprotect" => "unprotected",
        "cancel" => "cancelled",
        "reopen" => "reopened",
        "trash_succeeded" => "trashed",
        "restore" => "restored",
        "went_missing" => "missing",
        _ => return None,
    })
}

/// A choice that no longer fits the file is skipped. Another run may have changed it.
fn settled(result: Result<bool, Error>) -> Result<bool, Error> {
    match result {
        Err(Error::Transition(_)) => Ok(false),
        other => other,
    }
}

fn key(info: &FileInfo) -> (Vec<u8>, Vec<u8>) {
    (info.volume_id.clone(), info.resource_id.clone())
}

/// Stays the same before and after a file gets a record.
fn file_id(info: &FileInfo) -> String {
    let bytes = info.volume_id.iter().chain(&info.resource_id);
    bytes.map(|b| format!("{b:02x}")).collect()
}

fn text(name: Option<&std::ffi::OsStr>) -> String {
    name.unwrap_or_default().to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests;
