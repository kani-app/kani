CREATE TABLE replaced_chapters (
    chapter_id  INTEGER PRIMARY KEY REFERENCES chapters(id) ON DELETE CASCADE,
    replaced_by INTEGER NOT NULL REFERENCES chapters(id) ON DELETE CASCADE,
    file_path   TEXT    NOT NULL,
    replaced_at INTEGER NOT NULL
);
CREATE INDEX idx_replaced_chapters_by ON replaced_chapters(replaced_by);
