ALTER TABLE manga ADD COLUMN authors_overridden BOOLEAN NOT NULL DEFAULT 0;
ALTER TABLE manga ADD COLUMN artists_overridden BOOLEAN NOT NULL DEFAULT 0;
ALTER TABLE manga ADD COLUMN tags_overridden BOOLEAN NOT NULL DEFAULT 0;

UPDATE manga SET authors_overridden = 1, artists_overridden = 1
WHERE id IN (SELECT manga_id FROM manga_local_authors);
UPDATE manga SET tags_overridden = 1 WHERE id IN (SELECT manga_id FROM manga_local_tags);
