ALTER TABLE sources ADD COLUMN unrestricted_approved BOOLEAN NOT NULL DEFAULT 0;

UPDATE sources
SET unrestricted_approved = 1
WHERE unrestricted_http = 1 AND enabled = 1 AND deleted_at IS NULL;

UPDATE sources
SET enabled = 1
WHERE load_error IS NOT NULL AND deleted_at IS NULL;

CREATE VIEW source_status AS
SELECT id,
       CASE
           WHEN deleted_at IS NOT NULL THEN 'removed'
           WHEN enabled = 0 THEN 'off'
           WHEN unrestricted_http = 1 AND unrestricted_approved = 0 THEN 'needs_approval'
           WHEN load_error IS NOT NULL THEN 'failed'
           ELSE 'on'
       END AS status
FROM sources;
