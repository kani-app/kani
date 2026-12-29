DELETE FROM source_preferences
WHERE source_id IN (SELECT id FROM sources WHERE deleted_at IS NOT NULL);

DELETE FROM source_health
WHERE source_id IN (SELECT id FROM sources WHERE deleted_at IS NOT NULL);

DELETE FROM source_circuit_breakers
WHERE source_id IN (SELECT id FROM sources WHERE deleted_at IS NOT NULL);

UPDATE sources
SET enabled = 0,
    favourited = 0,
    download_concurrency = NULL,
    load_error = NULL,
    browser_enabled = 1,
    local_hosts = NULL
WHERE deleted_at IS NOT NULL;
