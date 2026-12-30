CREATE VIEW allowed_chapters AS
SELECT c.id, c.manga_id, c.chapter_number, c.download_status, c.page_count,
       COALESCE(sp.priority, -1) AS scanlator_priority
FROM chapters c
JOIN manga m ON m.id = c.manga_id
LEFT JOIN scanlator_preferences sp ON sp.id = (
    SELECT own.id FROM scanlator_preferences own
    WHERE (own.manga_id = c.manga_id OR own.manga_id IS NULL)
      AND own.scanlator = COALESCE(c.scanlator, 'Unknown')
    ORDER BY own.manga_id IS NULL
    LIMIT 1
)
WHERE (c.is_orphaned = 0 OR c.download_status = 2)
  AND COALESCE(sp.blocked, 0) = 0
  AND (
      m.scanlator_mode != 'whitelist'
      OR sp.id IS NOT NULL
      OR NOT EXISTS (
          SELECT 1 FROM scanlator_preferences listed
          WHERE listed.manga_id = c.manga_id OR listed.manga_id IS NULL
      )
  );
