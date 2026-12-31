CREATE TABLE series_checks (
    manga_id   INTEGER PRIMARY KEY REFERENCES manga(id) ON DELETE CASCADE,
    checked_at DATETIME NOT NULL,
    outcome    TEXT NOT NULL CHECK (outcome IN ('found', 'nothing', 'failed', 'skipped')),
    found      INTEGER NOT NULL DEFAULT 0,
    reason     TEXT,
    detail     TEXT
);

CREATE TABLE chapters_to_announce (
    chapter_id INTEGER PRIMARY KEY REFERENCES chapters(id) ON DELETE CASCADE
);

INSERT OR IGNORE INTO role_permissions (role_slug, permission)
VALUES ('admin', 'settings:edit_scan'), ('admin', 'settings:edit_download');

DELETE FROM role_permissions
WHERE role_slug = 'user'
  AND permission IN ('settings:edit_scan', 'settings:edit_download')
  AND NOT EXISTS (SELECT 1 FROM users);
