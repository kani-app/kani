CREATE TABLE user_manga_notes (
    user_id  INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    manga_id INTEGER NOT NULL REFERENCES manga(id) ON DELETE CASCADE,
    note     TEXT    NOT NULL,
    PRIMARY KEY (user_id, manga_id)
);
CREATE INDEX idx_user_manga_notes_manga ON user_manga_notes(manga_id);

INSERT INTO user_manga_notes (user_id, manga_id, note)
SELECT admin.id, m.id, m.notes
FROM manga m, (SELECT MIN(user_id) AS id FROM user_roles WHERE role_slug = 'admin') admin
WHERE admin.id IS NOT NULL AND TRIM(COALESCE(m.notes, '')) <> '';

ALTER TABLE manga DROP COLUMN notes;
