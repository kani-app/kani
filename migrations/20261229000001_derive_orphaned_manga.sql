ALTER TABLE manga DROP COLUMN is_orphaned;

CREATE VIEW orphaned_manga AS
SELECT m.id
FROM manga m
JOIN sources s ON s.id = m.source_id
WHERE s.deleted_at IS NOT NULL;
