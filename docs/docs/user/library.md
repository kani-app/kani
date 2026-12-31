# Library and Discovery

The library is the home screen for titles you follow. Sources remain responsible for remote
browsing and chapter discovery; the library stores the local copy of each followed title and its
per-user state.

![Desktop library with search, filters, and fictional titles](../img/screenshots/library-desktop.png)

## Find and add a title

Use **Search** to search all enabled sources, or open **Sources** and search one source directly.
Open a result to inspect its description and chapters before adding it to the library. If a title
already exists locally, Kani links to the library entry instead of creating another copy.

Adding a title records its source identity and metadata. It does not necessarily download every
chapter. Configure download rules on the manga page or download chapters manually.

## Browse the library

The library supports text search, category tabs, source and status filters, sort order, and card
size. Filters that are on are listed above the titles with the number of titles they leave, and each
can be taken off there. They are part of the address, so a useful view can be bookmarked. The sort
order and card size are remembered on each device.

Without filters, the continue-reading shelf shows the titles you have started and not finished, the
latest first.

A chapter counts as new until you read it or dismiss it, and each person has their own count. A card
shows how many its title has, and Updates in the menu shows the total for the titles you follow. You
follow a title when you add it, import it, or read one of its chapters, until you drop it. **Show
under Updates** in its tracking panel changes that.

On smaller screens, one button next to the search opens sorting, filters and display options.

The menu at the top leads to categories, collections, duplicates and the trash.

![Mobile library using the compact layout](../img/screenshots/library-mobile.png)

## Categories and collections

Categories are explicit labels assigned to titles. Create, rename, order, and remove them under
**Settings → Library**, then assign them from a manga page or the library's bulk-selection bar.
Deleting a category does not delete its manga. Everyone on the server shares the same categories.

Collections are reusable groupings defined under **Settings → Collections**. Saved searches retain
a set of library filters so it can be reopened without rebuilding the query. Use categories for
curated ownership and saved searches for a dynamic view.

## Bulk actions

Press **Select** at the top of the library, or hold a card, to assign categories, refresh or scan several titles,
change supported settings, or move titles to trash. Available actions depend on your permissions.
Destructive actions require confirmation.

## Refresh and scan

**Refresh details** in the library's menu asks the sources for current covers, titles and
descriptions. It does not look for new chapters.

**Scan for chapters** in the same menu looks for new chapters, as does scanning one title or a
selection. Every scan does the same, whether you or the schedule started it: new chapters appear
under Updates, and are downloaded when automatic download is on for the title or one of its
categories. The first time Kani lists a title's chapters, after adding or importing it, none of them
count as new.

In a category or a collection it scans only what that tab shows. Updates says when Kani last
looked, can start a scan, and lists the sources it could not check with the reason. The page of a
title says so too.

Per-title auto-scan and global scan scheduling are configured separately.

If a source is disabled or unavailable, the local library entry and downloaded chapters remain
available. Remote refresh, migration, and missing-page downloads require a working source.

## Remove and restore

**Move to trash** takes a series out of the library for everyone and offers Undo. Its downloads, progress, and
notes stay until it is deleted from the trash. Restore it from its own page or under **Settings → Trash**,
where an administrator can also delete it for good. How long the trash keeps a series is a maintenance
setting.

See also [Manga and chapters](manga-chapters.md), [Importing and migration](import-migration.md),
and [Storage](../admin/storage.md).
