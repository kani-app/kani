CREATE TABLE user_manga_tracking_new (
    user_id  INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    manga_id INTEGER NOT NULL REFERENCES manga(id) ON DELETE CASCADE,
    status   INTEGER CHECK (status IN (0, 1, 2, 3, 4, 5)),
    score    REAL,
    tracking_enabled BOOLEAN,
    last_seen_at DATETIME,
    reading_direction TEXT NOT NULL DEFAULT 'rtl',
    notify_new_chapters BOOLEAN NOT NULL DEFAULT TRUE,
    reader_prefs TEXT,
    PRIMARY KEY (user_id, manga_id)
);

INSERT INTO user_manga_tracking_new (user_id, manga_id, status, score, tracking_enabled, last_seen_at,
                                     reading_direction, notify_new_chapters, reader_prefs)
SELECT user_id, manga_id,
       CASE WHEN status = 0 AND score IS NULL AND NOT EXISTS (
                SELECT 1 FROM user_chapter_tracking uct JOIN chapters c ON c.id = uct.chapter_id
                WHERE uct.user_id = umt.user_id AND c.manga_id = umt.manga_id
                  AND (uct.is_read OR uct.last_page_read > 0))
            THEN NULL ELSE status END,
       score, tracking_enabled, last_seen_at, reading_direction, notify_new_chapters, reader_prefs
FROM user_manga_tracking umt;

DROP TABLE user_manga_tracking;
ALTER TABLE user_manga_tracking_new RENAME TO user_manga_tracking;
