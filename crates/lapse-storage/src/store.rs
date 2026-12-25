use chrono::{DateTime, Utc};
use lapse_core::clock::Clock;
use lapse_core::file::{Event, FileRecord, State, TransitionError};
use lapse_core::time::{Lifespan, Schedule};
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::names::{event_name, state_from_name, state_name};

pub(crate) const MIGRATIONS: &[&str] = &[include_str!("schema.sql"), include_str!("folders.sql")];

#[derive(Debug)]
pub enum Error {
    Sqlite(rusqlite::Error),
    Io(std::io::Error),
    Transition(TransitionError),
    NotFound,
    Paused,
    /// The database is damaged. Nothing was changed.
    Corrupt(String),
    /// The database was written by a newer Lapse.
    NewerSchema(usize),
    AlreadyTracked,
    DuplicateOperation,
    /// Use `schedule`, `remove_due` or `remove_confirmed` for this event.
    WrongMethod,
    NonUtf8Path,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

impl From<TransitionError> for Error {
    fn from(error: TransitionError) -> Self {
        Self::Transition(error)
    }
}

/// Snapshot used later to prove a file is still the same one. Ids are opaque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileInfo {
    pub path: PathBuf,
    pub platform_reference: Vec<u8>,
    pub volume_id: Vec<u8>,
    pub resource_id: Vec<u8>,
    pub size_bytes: u64,
    pub modified_at_ns: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredFile {
    pub id: String,
    pub info: FileInfo,
    pub record: FileRecord,
}

/// A folder that Lapse watches. The ids are opaque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    pub path: PathBuf,
    pub volume: String,
    pub object_id: String,
    /// Files that were there before this time are not new.
    pub since: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    pub event: String,
    pub state: State,
    pub reason: Option<String>,
    pub occurred_at: DateTime<Utc>,
    pub operation_id: Option<String>,
    pub result: Option<String>,
    pub trash_path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEvent {
    pub file_id: String,
    pub event: String,
    pub state: State,
    pub reason: Option<String>,
    pub occurred_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
    pub trash_path: Option<PathBuf>,
}

/// Two processes may have it open: the window and a run started by the system. Every change is one
/// transaction that checks the file's revision, so the slower one fails instead of overwriting.
#[derive(Debug)]
pub struct Store {
    pub(crate) conn: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, Error> {
        create_private(path).map_err(Error::Io)?;
        let mut conn = Connection::open(path)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        // fullfsync makes commits survive power loss on macOS; other systems ignore it.
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA fullfsync = ON;")?;
        let check: String = conn.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
        if check != "ok" {
            return Err(Error::Corrupt(check));
        }
        migrate(&mut conn, MIGRATIONS)?;
        Ok(Self { conn })
    }

    pub fn add_file(&mut self, info: &FileInfo, clock: &impl Clock) -> Result<String, Error> {
        let now = clock.now().timestamp_micros();
        let state = state_name(FileRecord::detected().state());
        let tx = self.write()?;
        let id: String = tx
            .query_row(
                "INSERT INTO files (last_known_path, platform_reference, volume_id, resource_id,
                     size_bytes, modified_at_ns, created_at_utc, state, revision)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0) RETURNING id",
                params![
                    info.path.to_str().ok_or(Error::NonUtf8Path)?,
                    info.platform_reference,
                    info.volume_id,
                    info.resource_id,
                    info.size_bytes,
                    info.modified_at_ns,
                    now,
                    state,
                ],
                |r| r.get(0),
            )
            .map_err(|e| on_unique(e, Error::AlreadyTracked))?;
        tx.execute(
            "INSERT INTO events (file_id, type, state, occurred_at_utc) VALUES (?1, ?2, ?2, ?3)",
            params![id, state, now],
        )?;
        tx.commit()?;
        Ok(id)
    }

    pub fn file(&self, id: &str) -> Result<StoredFile, Error> {
        load(&self.conn, id)
    }

    pub fn files(&self) -> Result<Vec<StoredFile>, Error> {
        let mut query = self
            .conn
            .prepare(&format!("{SELECT_FILE} ORDER BY f.rowid"))?;
        let mut rows = query.query([])?;
        let mut files = Vec::new();
        while let Some(row) = rows.next()? {
            files.push(read_file(row)?);
        }
        Ok(files)
    }

    pub fn history(&self, id: &str) -> Result<Vec<HistoryEntry>, Error> {
        let mut query = self.conn.prepare(
            "SELECT type, state, reason_code, occurred_at_utc, operation_id, result, trash_path
             FROM events WHERE file_id = ?1 ORDER BY id",
        )?;
        let mut rows = query.query([id])?;
        let mut history = Vec::new();
        while let Some(row) = rows.next()? {
            history.push(HistoryEntry {
                event: row.get(0)?,
                state: read_state(row.get(1)?)?,
                reason: row.get(2)?,
                occurred_at: read_time(row.get(3)?)?,
                operation_id: row.get(4)?,
                result: row.get(5)?,
                trash_path: row.get::<_, Option<String>>(6)?.map(PathBuf::from),
            });
        }
        Ok(history)
    }

    /// Every event of every file with its deadline, oldest first.
    pub fn events(&self) -> Result<Vec<FileEvent>, Error> {
        let mut query = self.conn.prepare(
            "SELECT e.file_id, e.type, e.state, e.reason_code, e.occurred_at_utc, s.expires_at_utc,
                 e.trash_path
             FROM events e LEFT JOIN schedules s ON s.id = e.schedule_id ORDER BY e.id",
        )?;
        let mut rows = query.query([])?;
        let mut events = Vec::new();
        while let Some(row) = rows.next()? {
            events.push(FileEvent {
                file_id: row.get(0)?,
                event: row.get(1)?,
                state: read_state(row.get(2)?)?,
                reason: row.get(3)?,
                occurred_at: read_time(row.get(4)?)?,
                expires_at: row.get::<_, Option<i64>>(5)?.map(read_time).transpose()?,
                trash_path: row.get::<_, Option<String>>(6)?.map(PathBuf::from),
            });
        }
        Ok(events)
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>, Error> {
        let sql = "SELECT value FROM settings WHERE key = ?1";
        Ok(self.conn.query_row(sql, [key], |r| r.get(0)).optional()?)
    }

    pub fn set_setting(&mut self, key: &str, value: &str) -> Result<(), Error> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            [key, value],
        )?;
        Ok(())
    }

    /// In the order that the user added them.
    pub fn folders(&self) -> Result<Vec<Folder>, Error> {
        let mut query = self
            .conn
            .prepare("SELECT path, volume, object_id, since_utc FROM folders ORDER BY rowid")?;
        let mut rows = query.query([])?;
        let mut folders = Vec::new();
        while let Some(row) = rows.next()? {
            folders.push(Folder {
                path: PathBuf::from(row.get::<_, String>(0)?),
                volume: row.get(1)?,
                object_id: row.get(2)?,
                since: read_time(row.get(3)?)?,
            });
        }
        Ok(folders)
    }

    /// Replaces all watched folders. Schedules in a folder that is no longer watched are
    /// cancelled, because Lapse does not touch files there.
    pub fn set_folders(&mut self, folders: &[Folder], clock: &impl Clock) -> Result<(), Error> {
        let old = self.folders()?;
        let files = self.files()?;
        let tx = self.write()?;
        tx.execute("DELETE FROM folders", [])?;
        for folder in folders {
            tx.execute(
                "INSERT INTO folders (path, volume, object_id, since_utc) VALUES (?1, ?2, ?3, ?4)",
                params![
                    folder.path.to_str().ok_or(Error::NonUtf8Path)?,
                    folder.volume,
                    folder.object_id,
                    folder.since.timestamp_micros(),
                ],
            )?;
        }
        let kept = |id: &str| folders.iter().any(|f| f.object_id == id);
        for gone in old.iter().filter(|f| !kept(&f.object_id)) {
            for file in &files {
                if file.record.schedule().is_some() && file.info.path.parent() == Some(&gone.path) {
                    let revision = file.record.revision();
                    match record(&tx, &file.id, Event::Cancel, revision, clock, None) {
                        // A file that is being moved right now has no schedule to cancel.
                        Ok(_) | Err(Error::Transition(_)) => {}
                        Err(error) => return Err(error),
                    }
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn paused(&self) -> Result<bool, Error> {
        Ok(self.setting("paused")?.as_deref() == Some("true"))
    }

    pub fn set_paused(&mut self, paused: bool) -> Result<(), Error> {
        self.set_setting("paused", if paused { "true" } else { "false" })
    }

    /// Replaces the stored snapshot without touching the deadline. Only for a proven rename of
    /// the same file, or after the user reviewed the change.
    pub fn update_info(&mut self, id: &str, info: &FileInfo) -> Result<(), Error> {
        write_info(&self.conn, id, info)
    }

    /// Sets or extends a deadline and stores `info` as the identity to verify later.
    pub fn schedule(
        &mut self,
        id: &str,
        lifespan: Lifespan,
        info: &FileInfo,
        expected_revision: u64,
        clock: &impl Clock,
    ) -> Result<State, Error> {
        let tx = self.write()?;
        write_info(&tx, id, info)?;
        let state = record(
            &tx,
            id,
            Event::Schedule(lifespan),
            expected_revision,
            clock,
            None,
        )?;
        tx.commit()?;
        Ok(state)
    }

    /// Applies any event except scheduling and removal, which have their own methods.
    pub fn apply(
        &mut self,
        id: &str,
        event: Event,
        expected_revision: u64,
        clock: &impl Clock,
    ) -> Result<State, Error> {
        if let Event::Schedule(_)
        | Event::BeginRemoval
        | Event::ConfirmRemoval
        | Event::TrashSucceeded
        | Event::TrashFailed = event
        {
            return Err(Error::WrongMethod);
        }
        let tx = self.write()?;
        let state = record(&tx, id, event, expected_revision, clock, None)?;
        tx.commit()?;
        Ok(state)
    }

    /// Starts a transaction that rolls back unless committed.
    pub(crate) fn write(&mut self) -> Result<rusqlite::Transaction<'_>, Error> {
        Ok(self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?)
    }
}

fn write_info(conn: &Connection, id: &str, info: &FileInfo) -> Result<(), Error> {
    conn.execute(
        "UPDATE files SET last_known_path = ?2, platform_reference = ?3, volume_id = ?4,
             resource_id = ?5, size_bytes = ?6, modified_at_ns = ?7 WHERE id = ?1",
        params![
            id,
            info.path.to_str().ok_or(Error::NonUtf8Path)?,
            info.platform_reference,
            info.volume_id,
            info.resource_id,
            info.size_bytes,
            info.modified_at_ns,
        ],
    )
    .map_err(|e| on_unique(e, Error::AlreadyTracked))?;
    Ok(())
}

/// Applies `event` and saves the new state, schedule and history entry in the caller's transaction.
pub(crate) fn record(
    tx: &Connection,
    id: &str,
    event: Event,
    expected_revision: u64,
    clock: &impl Clock,
    reason: Option<&str>,
) -> Result<State, Error> {
    let mut file = load(tx, id)?.record;
    let state = file.apply(event, expected_revision, clock)?;

    let mut schedule_id: Option<i64> = tx
        .query_row(
            "SELECT id FROM schedules WHERE file_id = ?1 AND active = 1",
            [id],
            |r| r.get(0),
        )
        .optional()?;
    // Triggers require closing the old schedule first and opening a new one last.
    if file.schedule().is_none() || matches!(event, Event::Schedule(_)) {
        tx.execute(
            "UPDATE schedules SET active = 0 WHERE id = ?1",
            [schedule_id],
        )?;
    }
    tx.execute(
        "UPDATE files SET state = ?2, revision = ?3 WHERE id = ?1",
        params![id, state_name(state), file.revision()],
    )?;
    if let Some(schedule) = file.schedule() {
        let reminded_at = schedule.reminded_at().map(|at| at.timestamp_micros());
        if let Event::Schedule(_) = event {
            tx.execute(
                "INSERT INTO schedules (file_id, expires_at_utc, reminder_due_at) VALUES (?1, ?2, ?3)",
                params![
                    id,
                    schedule.expires_at().timestamp_micros(),
                    schedule.remind_at().timestamp_micros(),
                ],
            )?;
            schedule_id = Some(tx.last_insert_rowid());
        } else {
            tx.execute(
                "UPDATE schedules SET reminded_at = ?2 WHERE id = ?1",
                params![schedule_id, reminded_at],
            )?;
        }
    }
    tx.execute(
        "INSERT INTO events (file_id, schedule_id, type, state, reason_code, occurred_at_utc)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            id,
            schedule_id,
            event_name(event),
            state_name(state),
            reason,
            clock.now().timestamp_micros(),
        ],
    )?;
    Ok(state)
}

const SELECT_FILE: &str = "SELECT f.id, f.last_known_path, f.platform_reference, f.volume_id,
        f.resource_id, f.size_bytes, f.modified_at_ns, f.state, f.revision,
        s.expires_at_utc, s.reminder_due_at, s.reminded_at
    FROM files f LEFT JOIN schedules s ON s.file_id = f.id AND s.active = 1";

fn load(conn: &Connection, id: &str) -> Result<StoredFile, Error> {
    let mut query = conn.prepare(&format!("{SELECT_FILE} WHERE f.id = ?1"))?;
    let mut rows = query.query([id])?;
    read_file(rows.next()?.ok_or(Error::NotFound)?)
}

fn read_file(row: &Row) -> Result<StoredFile, Error> {
    let id: String = row.get(0)?;
    let corrupt = || Error::Corrupt(format!("file record {id}"));
    let schedule = match row.get::<_, Option<i64>>(9)? {
        None => None,
        Some(expires_at) => {
            let reminded_at = row.get::<_, Option<i64>>(11)?.map(read_time).transpose()?;
            let remind_at = read_time(row.get(10)?)?;
            let schedule = Schedule::restore(read_time(expires_at)?, remind_at, reminded_at);
            Some(schedule.ok_or_else(corrupt)?)
        }
    };
    let state = read_state(row.get(7)?)?;
    let record = FileRecord::restore(state, schedule, row.get(8)?).ok_or_else(corrupt)?;
    Ok(StoredFile {
        info: FileInfo {
            path: PathBuf::from(row.get::<_, String>(1)?),
            platform_reference: row.get(2)?,
            volume_id: row.get(3)?,
            resource_id: row.get(4)?,
            size_bytes: row.get(5)?,
            modified_at_ns: row.get(6)?,
        },
        record,
        id,
    })
}

fn read_state(name: String) -> Result<State, Error> {
    state_from_name(&name).ok_or_else(|| Error::Corrupt(format!("state {name}")))
}

fn read_time(micros: i64) -> Result<DateTime<Utc>, Error> {
    DateTime::from_timestamp_micros(micros).ok_or_else(|| Error::Corrupt(format!("time {micros}")))
}

pub(crate) fn on_unique(error: rusqlite::Error, replacement: Error) -> Error {
    match error.sqlite_error() {
        Some(e) if e.extended_code.get() == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE => replacement,
        _ => Error::Sqlite(error),
    }
}

/// Creates the database file readable by this user only. SQLite's own files copy its permissions.
fn create_private(path: &Path) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.append(true).create(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path).map(drop)
}

pub(crate) fn migrate(conn: &mut Connection, migrations: &[&str]) -> Result<(), Error> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version: usize = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let pending = migrations
        .get(version..)
        .ok_or(Error::NewerSchema(version))?;
    for sql in pending {
        tx.execute_batch(sql)?;
    }
    tx.pragma_update(None, "user_version", migrations.len())?;
    tx.commit()?;
    Ok(())
}
