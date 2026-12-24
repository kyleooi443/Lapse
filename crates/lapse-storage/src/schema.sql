CREATE TABLE files (
    id TEXT PRIMARY KEY DEFAULT (lower(hex(randomblob(16)))),
    last_known_path TEXT NOT NULL,
    platform_reference BLOB NOT NULL,
    volume_id BLOB NOT NULL,
    resource_id BLOB NOT NULL,
    size_bytes INTEGER NOT NULL,
    modified_at_ns INTEGER NOT NULL,
    created_at_utc INTEGER NOT NULL,
    state TEXT NOT NULL CHECK (state IN (
        'detected', 'pending', 'ignored', 'scheduled', 'expiring_soon', 'due', 'deferred',
        'review_required', 'protected', 'cancelled', 'moving_to_trash', 'trashed', 'failed',
        'restored', 'missing')),
    revision INTEGER NOT NULL
) STRICT;

-- Two live records for one file would let a schedule bypass the other's protection.
CREATE UNIQUE INDEX one_live_record_per_file ON files (volume_id, resource_id)
    WHERE state NOT IN ('trashed', 'missing');

-- Times are microseconds since 1970 UTC.
CREATE TABLE schedules (
    id INTEGER PRIMARY KEY,
    file_id TEXT NOT NULL REFERENCES files (id),
    expires_at_utc INTEGER NOT NULL,
    reminder_due_at INTEGER NOT NULL,
    reminded_at INTEGER,
    active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1))
) STRICT;

CREATE UNIQUE INDEX one_active_schedule_per_file ON schedules (file_id) WHERE active = 1;

CREATE TRIGGER schedule_insert_needs_removable_file BEFORE INSERT ON schedules
WHEN NEW.active = 1 AND (SELECT state FROM files WHERE id = NEW.file_id) NOT IN (
    'scheduled', 'expiring_soon', 'due', 'deferred', 'review_required', 'moving_to_trash')
BEGIN SELECT RAISE(ABORT, 'file cannot have an active schedule'); END;

CREATE TRIGGER schedule_update_needs_removable_file BEFORE UPDATE ON schedules
WHEN NEW.active = 1 AND (SELECT state FROM files WHERE id = NEW.file_id) NOT IN (
    'scheduled', 'expiring_soon', 'due', 'deferred', 'review_required', 'moving_to_trash')
BEGIN SELECT RAISE(ABORT, 'file cannot have an active schedule'); END;

CREATE TRIGGER state_change_needs_schedule_closed BEFORE UPDATE OF state ON files
WHEN NEW.state NOT IN (
    'scheduled', 'expiring_soon', 'due', 'deferred', 'review_required', 'moving_to_trash')
    AND EXISTS (SELECT 1 FROM schedules WHERE file_id = NEW.id AND active = 1)
BEGIN SELECT RAISE(ABORT, 'file still has an active schedule'); END;

CREATE TABLE events (
    id INTEGER PRIMARY KEY,
    file_id TEXT NOT NULL REFERENCES files (id),
    schedule_id INTEGER REFERENCES schedules (id),
    operation_id TEXT UNIQUE,
    type TEXT NOT NULL,
    state TEXT NOT NULL,
    reason_code TEXT,
    occurred_at_utc INTEGER NOT NULL,
    -- Set on removal intents only: NULL until the outcome is known.
    result TEXT,
    trash_path TEXT
) STRICT;

CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT;
