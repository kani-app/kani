ALTER TABLE sources ADD COLUMN origin_repo TEXT;
ALTER TABLE sources ADD COLUMN author_key TEXT;
ALTER TABLE sources ADD COLUMN available_version TEXT;
ALTER TABLE sources ADD COLUMN available_repo_id INTEGER;

UPDATE sources
SET origin_repo = (
    SELECT json_extract(a.details, '$.repo')
    FROM audit_log a
    WHERE a.action IN ('source.install', 'source.update')
      AND a.target = sources.name
      AND json_valid(a.details)
      AND a.id > COALESCE(
          (SELECT MAX(d.id) FROM audit_log d
           WHERE d.action = 'source.delete' AND d.target = sources.name), 0)
    ORDER BY a.id DESC
    LIMIT 1
)
WHERE deleted_at IS NULL;
