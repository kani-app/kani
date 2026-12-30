ALTER TABLE manga ADD COLUMN chapters_listed BOOLEAN NOT NULL DEFAULT 0;

UPDATE manga SET chapters_listed = 1 WHERE id IN (SELECT manga_id FROM chapters);
