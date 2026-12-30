CREATE TABLE user_favourite_sources (
    user_id   INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    source_id INTEGER NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
    PRIMARY KEY (user_id, source_id)
);

INSERT INTO user_favourite_sources (user_id, source_id)
SELECT u.id, s.id
FROM users u CROSS JOIN sources s
WHERE s.favourited = 1 AND s.deleted_at IS NULL;

ALTER TABLE sources DROP COLUMN favourited;
