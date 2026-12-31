ALTER TABLE user_manga_tracking ADD COLUMN followed BOOLEAN;

INSERT INTO user_manga_tracking (user_id, manga_id, followed)
SELECT (SELECT id FROM users), id, TRUE FROM manga WHERE (SELECT COUNT(*) FROM users) = 1
ON CONFLICT (user_id, manga_id) DO UPDATE SET followed = TRUE WHERE status IS NOT 2;

CREATE INDEX idx_chapters_discovered ON chapters(discovered_at) WHERE discovered_at IS NOT NULL;

CREATE VIEW followed_series AS
SELECT u.id AS user_id, m.id AS manga_id
FROM users u
CROSS JOIN manga m
LEFT JOIN user_manga_tracking t ON t.user_id = u.id AND t.manga_id = m.id
WHERE COALESCE(t.followed, t.status IS NOT 2 AND EXISTS (
    SELECT 1 FROM chapters c JOIN user_chapter_tracking r ON r.chapter_id = c.id
    WHERE c.manga_id = m.id AND r.user_id = u.id
));

CREATE VIEW released_chapters AS
SELECT c.id, c.manga_id, c.chapter_number, c.discovered_at
FROM chapters c
JOIN manga m ON m.id = c.manga_id
JOIN allowed_chapters allowed ON allowed.id = c.id
WHERE c.discovered_at IS NOT NULL
  AND m.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM allowed_chapters earlier
      WHERE earlier.manga_id = c.manga_id
        AND earlier.chapter_number = c.chapter_number
        AND earlier.id < c.id
  );

CREATE VIEW new_chapters AS
SELECT u.id AS user_id, r.id, r.manga_id
FROM released_chapters r
CROSS JOIN users u
LEFT JOIN user_manga_tracking t ON t.user_id = u.id AND t.manga_id = r.manga_id
WHERE r.discovered_at >= u.created_at
  AND (t.last_seen_at IS NULL OR r.discovered_at > t.last_seen_at)
  AND NOT EXISTS (
      SELECT 1 FROM chapters version JOIN user_chapter_tracking read ON read.chapter_id = version.id
      WHERE version.manga_id = r.manga_id
        AND version.chapter_number = r.chapter_number
        AND read.user_id = u.id
        AND read.is_read
  );
