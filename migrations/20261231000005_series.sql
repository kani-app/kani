CREATE VIEW series AS
SELECT id,
       source_id,
       source_manga_id,
       COALESCE(local_name, name) AS name,
       COALESCE(local_description, description) AS description,
       COALESCE(local_status, status) AS status,
       cover_url,
       local_cover_path,
       cover_hash,
       auto_download,
       auto_scan,
       scanlator_mode,
       download_all_preferred_only,
       created_at,
       updated_at,
       deleted_at
FROM manga;

DELETE FROM manga_local_tags
WHERE id NOT IN (SELECT MIN(id) FROM manga_local_tags GROUP BY manga_id, name);
DELETE FROM manga_local_authors
WHERE id NOT IN (SELECT MIN(id) FROM manga_local_authors GROUP BY manga_id, role, name);
DROP INDEX idx_mlt_manga;
DROP INDEX idx_mla_manga;
CREATE UNIQUE INDEX idx_mlt_manga ON manga_local_tags (manga_id, name);
CREATE UNIQUE INDEX idx_mla_manga ON manga_local_authors (manga_id, role, name);

INSERT OR IGNORE INTO tags (name) SELECT name FROM manga_local_tags;
INSERT OR IGNORE INTO people (name) SELECT name FROM manga_local_authors;

CREATE TRIGGER manga_local_tags_named AFTER INSERT ON manga_local_tags BEGIN
    INSERT INTO tags (name) SELECT NEW.name WHERE NOT EXISTS (SELECT 1 FROM tags WHERE name = NEW.name);
END;

CREATE TRIGGER manga_local_authors_named AFTER INSERT ON manga_local_authors BEGIN
    INSERT INTO people (name) SELECT NEW.name WHERE NOT EXISTS (SELECT 1 FROM people WHERE name = NEW.name);
END;

CREATE VIEW series_tags AS
SELECT mt.manga_id, mt.tag_id
FROM manga_tags mt
JOIN manga m ON m.id = mt.manga_id
WHERE m.tags_overridden = 0
UNION ALL
SELECT l.manga_id, t.id
FROM manga_local_tags l
JOIN manga m ON m.id = l.manga_id
JOIN tags t ON t.name = l.name
WHERE m.tags_overridden = 1;

CREATE VIEW series_people AS
SELECT mp.manga_id, mp.role, mp.person_id
FROM manga_people mp
JOIN manga m ON m.id = mp.manga_id
WHERE CASE mp.role WHEN 'author' THEN m.authors_overridden ELSE m.artists_overridden END = 0
UNION ALL
SELECT l.manga_id, l.role, p.id
FROM manga_local_authors l
JOIN manga m ON m.id = l.manga_id
JOIN people p ON p.name = l.name
WHERE CASE l.role WHEN 'author' THEN m.authors_overridden ELSE m.artists_overridden END = 1;

DROP TRIGGER manga_fts_update;
CREATE TRIGGER manga_fts_update AFTER UPDATE OF name, local_name, description, local_description ON manga BEGIN
    DELETE FROM manga_fts WHERE manga_id = OLD.id;
    INSERT INTO manga_fts(manga_id, name, local_name, description, authors)
    VALUES (
        NEW.id,
        NEW.name,
        NEW.local_name,
        COALESCE(NEW.local_description, NEW.description),
        COALESCE((
            SELECT GROUP_CONCAT(n, ' ')
            FROM (
                SELECT p.name AS n FROM manga_people mp JOIN people p ON mp.person_id = p.id WHERE mp.manga_id = NEW.id
                UNION ALL
                SELECT name AS n FROM manga_local_authors WHERE manga_id = NEW.id
            )
        ), '')
    );
END;
UPDATE manga SET local_description = local_description WHERE local_description IS NOT NULL;
