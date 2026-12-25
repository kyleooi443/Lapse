-- Lapse used to watch one folder, kept in the settings.
CREATE TABLE folders (
    path TEXT PRIMARY KEY,
    volume TEXT NOT NULL,
    object_id TEXT NOT NULL,
    -- Files that were in the folder before this time are not new. Microseconds since 1970 UTC.
    since_utc INTEGER NOT NULL
) STRICT;

INSERT INTO folders
SELECT p.value, v.value, i.value,
    CAST(strftime('%s', a.value) AS INTEGER) * 1000000
FROM settings p, settings v, settings i, settings a
WHERE p.key = 'folder.path' AND v.key = 'folder.volume' AND i.key = 'folder.id'
    AND a.key = 'installed_at' AND strftime('%s', a.value) IS NOT NULL;

DELETE FROM settings WHERE key IN ('folder.path', 'folder.volume', 'folder.id', 'installed_at');
