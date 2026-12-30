CREATE VIEW kept_chapters AS
SELECT chapter_id FROM user_chapter_tracking WHERE is_read OR last_page_read > 0
UNION SELECT chapter_id FROM user_chapter_notes
UNION SELECT chapter_id FROM user_page_bookmarks
UNION SELECT chapter_id FROM replaced_chapters;
