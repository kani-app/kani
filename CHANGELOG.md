# Changelog

All notable changes to Kani are documented here.
Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
Kani uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [1.3.0] - 2026-12-31

### Security

- A source's saved password is never sent back, only whether there is one. In a source with a password, only people who
  may install sources can change the login. `GET /rest/sources/{id}/preferences` returns `saved` beside each value.
- A repository replaces a source that has no recorded author only after you confirm it.
- A repository is recognised however its address is written, so blocking it and noticing a changed key always work.
- Deleting a source ends its permission to reach your own network at once.
- A source's download limit must be 1-16. A limit outside that range could stop Kani or the source's downloads.

### Added

- `PATCH /rest/categories/members` adds series to some categories and takes them out of others, and
  `POST /rest/categories/members/count` says how many of a set of series each category holds.
- Updates shows when Kani last looked for new chapters and which sources could not be checked, and why. The page of a
  series says so too, and warns when its source no longer lists any chapters. `GET /rest/library/checks` returns it.
- First setup asks whether to look for new chapters automatically.
- You can follow a series or stop following it, in its tracking panel. Adding or importing a series follows it, and so
  does reading one of its chapters unless you drop it. If you are the only user, you follow your whole library.
- Updates in the menu shows how many new chapters your series have, and Upgrades how many better versions there are.
  `GET /rest/me/attention` returns these counts, and `POST /rest/recent_updates/dismiss` clears the new chapters.
- Reader apps that use OPDS find a **New chapters** list, with the downloaded chapters you have not read.
- Clicking a browser message about new chapters opens the series.

### Changed

- A chapter is new until you read it or dismiss it. Opening its series no longer clears it, and the library, the series,
  Updates and the menu always agree. The series page marks new chapters and can dismiss them, as can Updates.
- Updates has one row for each series you follow, with what is new first. A row opens the first new chapter, whether or
  not it is downloaded, and its arrow lists every new chapter with its own download. What you read or dismissed moves
  to **Earlier**. The page can start a scan, and its menu shows all series. A chapter is listed once, however many
  groups released it, and groups you blocked are left out. `GET /rest/updates` returns this.
- The page of a series opens at the chapter you are reading, and marks it. On a phone, the newer chapters are one tap away.
- A chapter looks the same on the page of its series, in Updates and in Downloads: downloaded, downloading, waiting,
  failed, damaged or not downloaded. Failed and damaged ones say why and offer another try.
- Reading status, score and categories are at the top of a series, which also says how many of its chapters you have
  read and downloaded. Its menu holds the link to the site, selecting chapters, dismissing new ones and the trash.
- Chapters are named the same everywhere, such as "Ch. 40 · Salt and paper", without repeating the number. OPDS puts the
  volume in the entry's text. File names stay as they are.
- The reader shows its bars when a chapter opens, on a computer too: the series, the chapter, the page, and the chapters
  before and after. Every reading mode ends a chapter on the same screen, which names the next one. The setting for that
  screen is gone.
- When you read from right to left, tapping the left side goes forward, like the arrow keys and swiping. If you chose
  what a side does, it stays as it was.
- The reader says which page could not be loaded and offers another try, says why a chapter could not be downloaded, and
  no longer waits for a chapter that does not exist. `GET /rest/chapter/{id}/place` returns a chapter's neighbours.
- The library's default order puts the series with the newest chapter first. It used to move a series to the top when
  you edited its settings, and ignored new chapters.
- The bell shows only what needs you: downloads that failed and series that could not be checked.
- On a new installation only administrators change the scan schedule and which categories download automatically. An
  existing installation keeps the permissions it has.
- Editing a series' details is one form with Save and Cancel. It starts from the values Kani shows now, asks before
  dropping unsaved changes, and "Use the source's" on a field undoes your edit to it.
- Notes on a series belong to the person who wrote them, and everyone can keep their own. Until now they were shared,
  although the page called them private. Existing notes go to the first administrator.
- A series has no reading status until you choose one or start a chapter. When you update, "Reading" is removed once
  from series where you have started no chapter and given no score, because opening a series used to set it.
- Removing a series works the same everywhere: it moves to the trash, for everyone, and the message offers Undo. The
  old text said downloads would be deleted. They stay until the series is deleted from the trash.
- Merging duplicates moves the other series to the trash instead of deleting it. The one you keep takes over what it
  lacks: reading progress, notes, bookmarks, status, score, tracker links, edits, cover, categories and rules.
- Adding a series that is in the trash offers to restore it, and its page says that it is in the trash.
  `POST /rest/sources/{id}/save/{manga_id}` answers 409 with the code `in_trash`.
- The library shows more of itself: the filters that are on are listed with the number of series they leave, and can be
  taken off one by one. The order you choose is remembered. A phone has one button for sorting, filters and display.
- Select is a button at the top of the library. On a phone, selecting takes over the bars at the top and the bottom.
- The menu of the library holds scanning, refreshing, categories, collections, duplicates and the trash.
- Continue reading says which page you are on, and only shows when nothing is filtered.
- `GET /rest/library` also returns `total`, the number of series on all pages.

### Fixed

- Settings no longer keeps its loading placeholder above the list, and a page that loads slowly no longer draws itself
  over the page you opened after it.
- Link… in Settings finds series again for an import that could not be placed. Every search was refused, and Kani said
  that there were no matches.
- A chapter whose file is found damaged says so, instead of only looking as if it was never downloaded.
- A chapter whose download failed while no page was open says that it failed.
- The chapter filters no longer show above the Manage tab of a series.
- Every field and menu uses the same text size.
- Starting or cancelling a series' downloads keeps your place in its chapter list.
- Downloading ahead while you read gets as many chapters as you asked for. It stopped after the first one that was not
  downloaded yet.
- The reader's volume keys, media keys and down arrow go forward when you read from right to left.
- Counts on tabs and buttons stay in place when the sidebar is collapsed.
- `kani-cli repl` works on a `popular` endpoint that uses another one, as the scaffold's does.
- `kani-cli new --rust` creates a crate that `kani-cli build` finds and builds.
- `kani-cli build --all` fails when there is nothing to build, instead of reporting success.
- `kani-cli publish` and `repo add` refuse what Kani would refuse to install, and a version that is already published
  with different contents, unless given `--force`. They take the ID, name, version, and minimum Kani version from the
  extension itself, and never leave the index with a signature that no longer matches.
- A source whose page loads but matches nothing is reported as a problem instead of looking healthy and empty, and so is
  a series whose chapters all disappeared. The empty answer is no longer remembered, so a source recovers with its site.
- Source health says what failed last, why, and at which address, in the source's settings and in **Sources health**.
- An address for a source that does not exist says so.
- Checking an extension names both the field and the problem for every mistake in an expression.
- Changing a source's preference can no longer leave results from the old setting behind.
- Adding a series says what happened: that it was added, that it has no chapters yet and why, or why it failed, with a
  way to try again. After adding you can put it in categories there and then.
- The warning about a similar series names the source of each copy, and Cancel gives the Add button back.
- An import ends with a summary: how many series were added, were there already, need a match, or are in the trash.
- The page of a series that could not be loaded says why and offers to try again.
- Every scan does the same, whoever starts it: it reports progress, sends the "scan finished" webhook, looks for better
  versions, and can be stopped. A scan of one series that fails says why.
- "Scan all" in a category or collection scans only that. Its progress no longer shows on "Refresh details".
- A shorter scan interval takes effect at once.
- Chapters found just before Kani stopped are announced and downloaded after it starts again.
- Moving a series to another source marks the chapters its old source did not have yet as new.
- Continue opens the same chapter everywhere: the one you stopped in, or the next unread one after the chapter you last
  finished, downloaded or not. The button on a series names it.
- The shelf at the top of the library shows every series you have started, not only those with a finished chapter.
- Groups you allow or block for the whole library now count for the reader's Next as well.
- Your edits to a series count everywhere: filters, sorting, search, smart collections, statistics, OPDS, exports,
  duplicates, new downloads and "skip completed". The tag and people links of an edited series find it again.
- A backup carries your edits, custom covers, notes, bookmarks, collections and saved searches, and restoring brings them
  back.
- An import that waited for its source can be finished. Until now that always failed.
- Moving a series to another source no longer deletes chapters that someone read, noted or bookmarked and the new source
  lacks. They are kept like downloaded ones, and moving back brings them into the list again. A move to a source that
  lists no chapters is refused, and half-downloaded pages from the old source are no longer reused.
- Signing out closes the live connection in that tab.
- `/library`, `/statistics` and `/logs` open the library, the statistics and the logs.
- A Kindle export has the device in its file name, so it no longer has the same name as the plain EPUB.
- Webhook delivery records are removed after the retention period of the audit log. Until now they were kept for ever.
- Editing one detail of a series erased your other edits to it. Undoing an edit to its tags or people did nothing.
  In `PATCH /rest/manga/{id}/local_metadata`, a field left out is now unchanged, `null` clears the edit, and an empty
  list means none.
- The publication status chosen for a series was stored as a different one.
- A description typed just before closing the editor was lost, and an edit did not show on the page until a reload.
- "Set categories" from the library showed nothing ticked and replaced a series' categories. It now shows the current
  ones and changes only those you tick or untick.
- Opening a series marked it "Reading", and a tracker sync could then replace the status held on AniList or
  MyAnimeList. The status can also be set back to "Untracked", and a score can be cleared.
- A merge could turn a read chapter unread.
- Removing several series hid the ones that failed.
- A series in the trash still counted in statistics, filters, download history, tracker syncs, and backups, which
  brought it back to life on another server.
- Deleting from the trash left the files of renamed series behind, and emptying it left nothing in the audit log.
- Pressing Escape right after typing could close the details editor without asking.
- Notes typed just before leaving a page could be lost or saved to another series.
- In the library, holding a card could select it and at once deselect it, and a selected series could look
  unselected and still be deleted. Series that leave the view also leave the selection.
- If a series' categories, download filters or group preferences could not be loaded, the page showed none, and the
  next click could replace them. It now says so and offers to try again.
- On a computer, the scrollbar sat inside the page beside its content. It is now at the edge of the window, and
  lists line up with the controls above them.
- The library, Updates and a source's page could show old information until they were reloaded or opened twice:
  a series just added, chapters just found or read, or a source just replaced. They now refresh themselves.
- A series in the library links to its page on the source's site, as it already did when opened from the source.
- Resizing the window or changing the card size no longer reloads the library or a source and returns to page 1. The
  first title in view stays in view, and Back returns to the title that was opened.
- The card size works on phones, and Popular and Search in a source each keep their own page.
- Updates lists the newest finds first. Within a day it sorted by chapter number, so a chapter just found could be
  on the second page.
- The messages that Kani cannot be reached, has restarted, or has a new version to load were hidden behind the page
  header, so a new version waited until the page was reloaded by hand. They are now below the header.
- An import from Mihon stored ongoing series as completed, completed ones as on hiatus, and the rest as ongoing.
  Refreshing the details of a series corrects it.

## [1.2.0] - 2026-12-30

### Security

- **Two-factor authentication is now asked for when signing in.** Accounts that have it on need a code from
  their authenticator app, or a backup code, as well as their password. OPDS readers on those accounts must
  use an OPDS token instead of the password.
- Restoring a backup merges by default in the web interface and includes reading progress. Restoring
  settings or extension repositories, and replacing the library, need an administrator.
- Only an administrator can delete series from the trash for good. Everyone can still restore them.
- An extension that asks to contact any website no longer runs until someone who may install sources
  allows it. This is enforced by the server, and also applies when an update first asks for it.
  Sources that were already on stay approved.
- Replacing a source with one from a different author, or with an unsigned file, now needs
  confirmation. The API answers `428` with the code `author_changed` until the request is repeated
  with `confirm_author`.

### Added

- An administrator can reset a user's two-factor authentication under Accounts, and `kani-web
  --reset-two-factor USERNAME` does it from the server.
- The library's Source filter lists removed sources that still have series, and can show the series of
  every removed source at once.
- Every source shows its status: on, off, needs approval, or failed with the reason.
- `POST /rest/sources/{id}/approve_unrestricted`. Sources in the API now include `status` and
  `load_error`, and installing, updating, enabling and reloading a source return its `status`.
- Kani checks extension repositories for updates once a day. Sources with a newer version are marked in
  the source list and can be updated from their Settings tab. Nothing is installed automatically.
- A source's Settings tab shows which repository it was installed from. Sources in the API now include
  `origin`, `author_key`, `available_version` and `available_repo_id`.
- `POST /rest/chapters/download` and `POST /rest/chapters/delete_downloads` act on many chapters in one
  request and report how many were done, skipped and failed.
- **Put back the earlier copy** in a chapter's menu undoes a replacement until the trash is purged. In the
  API: `POST /rest/chapters/{id}/put_back`, and `has_earlier_copy` on chapters.
- `POST /rest/chapters/{id}/upgrade` accepts `candidate`, the offered chapter to use. The page list of a
  chapter includes `version`; a page requested with it as `v` can be cached for good.

### Changed

- **Refresh all** in the library is now **Refresh details**. It updates covers, titles and descriptions
  and leaves looking for new chapters to a scan.
- The comparison shown before replacing a chapter no longer has explanatory notes under it.
- Downloads from a source that refuses access now wait and are tried again after two minutes. Before,
  every queued download from that source failed at once.
- Installing or replacing an extension by hand is now recorded in the audit log and shows up at once
  on other open pages, as repository installs already did.
- While `KANI_LIBRARY_DIR` is set, as it is in the Docker image, the library folder can no longer be
  changed in Kani. The change was undone at the next start. Settings in the API include
  `library_path_fixed`.
- **For extension authors:** a `404`, or any other status outside `2xx`, is now a failure. It used to be read
  as an empty page. A `404` on a later page of a list still means the list has ended. A site that answers
  `404` for "no results" needs an `on_status` hook that returns `proceed()`.
- Installing a changed file under the same version now clears what the source's hooks had cached.

### Deprecated

- Changing a source's `name` or `version` through `PATCH /rest/sources/{id}`. It still works in 1.x and
  is removed in 2.0.

### Fixed

- A source whose site had moved or refused Kani showed an empty list or "Internal server error". The page now
  says what went wrong.
- Opening a source's page reset its error count in Sources health, even when nothing had been loaded from the
  site.
- After repeated failures a source stayed blocked for up to two minutes, even after installing a fixed version
  or reloading it. Both now lift the block.
- `kani-cli keygen` replaced an existing private key without asking. It now refuses.
- `kani-cli build kani-example`, the first command in the Rust guide, answered "extension not found".
- Replacing a chapter gave up the copy you had before the new one was downloaded. If that failed, the
  chapter was gone. Your copy now stays readable until the new one is complete.
- Replacing a chapter with your preferred group's version downloaded the same group's version again.
- After a replacement, the browser could keep showing the old pages.
- Two groups' versions of the same chapter could be saved to the same file, so downloading one overwrote
  the other.
- A chapter interrupted while being written to disk could leave a damaged file under its final name.
- "Save for offline" stored no pages for a chapter whose page count was not known.
- In Scroll and Webtoon mode, a chapter opened at the top instead of the page you had reached, and your
  place was then overwritten. Jumping to a page or changing the mode also returned to the top.
- A chapter read to its end by scrolling was not always marked as read.
- A page turned just before closing or leaving the reader was not saved.
- "Mark as unread from here" cleared the chapters before the one you chose. It now clears that chapter and the
  later ones. In the API: `POST /rest/manga/{id}/chapters/mark_from`.
- In the light theme, the reader's messages were nearly invisible on its black background.
- On a phone, **Upgrade** and **Assign volume** in the chapter list did nothing.
- On a phone, the navigation bar covered the buttons of some dialogs.
- On a phone, a series with a long title scrolled down by itself when it was opened.
- The reason for an upgrade was shown as an internal name instead of a sentence.
- New chapters found by a manual scan are downloaded when automatic download is on, as those found by a
  scheduled scan already were.
- "Refresh all" stored new chapters without listing them under Updates.
- After importing a library from Mihon, every existing chapter was listed as new.
- If adding a series stopped partway, a later scan could miss the remaining chapters or announce old ones
  as new.
- "Select all" on a series selected every chapter, but Download and Delete acted only on the ones already
  loaded on the page.
- Bulk actions in the library reported success for series that had failed.
- Cancelling the window that offers to move the library still changed the library folder. It now
  changes nothing.
- Moving the library is refused when the new folder already has files in it or contains the current
  library. A move that fails removes only what it copied, and downloads wait until it is finished.
- Repairing the library while its folder was missing or empty marked every chapter as not downloaded.
  It now stops and says why.
- The library check listed files of series in the trash, and copies set aside by a replacement, as
  orphaned files that could be deleted.
- New two-factor backup codes can be generated, and a backup code can switch two-factor authentication off.
- Restoring a backup brings back series whose titles resemble each other, can leave repositories out, and no
  longer marks read chapters as unread.
- A source used a setting's default only after someone saved it, although the settings page already showed
  it. Defaults now apply from the start.
- `$pref:key$` in a YAML extension's requests is filled in. It was sent as written. A key the extension
  does not declare is refused by `validate` and `check`.
- `kani-cli repl request` and `repl record` send what the server would: composite ids, preferences and
  request bodies were left out. `--pref key=value` sets a preference.
- In YAML extensions, `.map()`, `.join()` and the other list operations read a missing or `null` value as
  an empty list. One title without an artist could make the whole request fail.
- Chapter lists of several thousand entries could fail with `limit:max_iterations`. The limit now grows
  with the number of rows.
- Queued downloads start as soon as the previous one ends. Each used to wait up to 10 seconds, and one
  busy source held up the downloads and scans of every other source.
- Opening a chapter that is queued for download waits for it, and moves it to the front of the queue.
  It used to say "No pages found". A chapter that cannot be loaded now says so and offers a retry.
- The Read button on a series says "Start Reading" or "Continue Reading" again.
- On a phone, a series no longer lists its chapters twice.
- Scan on a series page waits for the scan and shows what it found. It always said there were no new
  chapters, and new ones appeared only after a reload.
- Your place in a chapter is saved at once. For up to 5 seconds it was missing from the rest of Kani, so
  Read could take you back to an earlier page.
- Failed downloads are listed on the Downloads page with their reason and a Retry button.
- `kani-web --help` and `--version` print and exit. They used to start the server, as did any mistyped
  argument; unknown arguments are now refused.
- Favourite sources are kept per user. Marking one changed it for everyone, including which sources
  their searches covered. Everyone starts with the current favourites. Search covers every enabled
  source until you have a favourite.
- "Trust new key" now works when an extension repository changes its key. Before, the only way was to
  remove the repository and add it again.
- Restoring a backup could leave an extension repository unusable until Kani was restarted.
- The Updates page and the list of orphaned series included series in the trash.
- Removing a series from the orphaned list said it was permanent. It moves to the trash, as it does
  elsewhere, and can now be undone.
- The repository page did not recognise an installed source whose name differed from its id.
- The setup wizard suggested `/library` even when another folder was configured, and continued to the
  next step when saving the folder failed.
- "What's new" opened on a brand new install.
- When many downloads ran at once, Kani could mark running ones as not downloaded and skip their
  "chapter downloaded" webhooks. Re-downloading a chapter with a different number of pages could also
  leave your reading position in the wrong place.
- An extension's rate limit applied only after a restart, and switching the source off and on removed
  it. It now applies as soon as the source runs, and an update that changes it takes effect at once.
- Switching on a source did not check its Kani version, required capabilities or hooks, so it could
  run until the next restart and then stop.
- Global search kept using a source's old filter defaults after an update.
- A Mihon import could not match a source installed since the last restart.
- Extension files placed on disk had no icon, description or languages.
- Two manual installs of the same extension at the same moment could fail or lose its file.
- Updating a source that was switched off switched it back on.
- A source that failed to load at startup was switched off for good, even after its file was fixed.
  It now stays on, is shown as failed, and is tried again at the next start. The upgrade switches
  these sources back on; one that you had switched off yourself while it was broken comes back too.
- One broken WASM file stopped the startup scan before it reached the remaining extensions.
- A failed attempt to switch a source on was saved as on, and the page showed no error.
- The preferences of a YAML source could not be opened while it was switched off.
- A deleted YAML source came back, switched off, at the next restart. Deleting a source now removes
  its file in either format, and startup no longer brings a deleted source back.
- Installing a source with the id of a deleted one gave it the deleted source's local network access,
  preferences and other settings. Deleting a source now clears them, and the upgrade clears them for
  sources that are already deleted.
- If a source's file could not be removed, the source kept running and could not be deleted again.
  It now stays listed, with the error shown, until the delete succeeds.
- Turning off a source removed the rate limit of every other source on the same domain.
- A reinstall that Kani finished after a crash left the source switched off.
- A series moved off a deleted source, or whose deleted source was reinstalled, stayed marked as
  orphaned. Scheduled scans, scan all, refresh all and duplicate detection skipped it, so new
  chapters were missed. Kani now works this out from the source itself, which also corrects series
  that were already marked wrongly.
- Importing a Mihon or Tachiyomi backup waited up to 30 seconds for every cover it could not fetch.
  Covers are now downloaded in the background after the import.
- The library showed a series' old source status for up to 30 seconds after a source was deleted or
  reinstalled, or the series was migrated.
- A chapter could not be downloaded again, with "already downloaded or in progress", after its
  download was cancelled while waiting or paused, or failed because the source was turned off,
  removed or temporarily paused after errors. The same happened to chapters of a "download all" that
  Kani was stopped in the middle of. Chapters that are already stuck are released at the next start.
- A download that fails before it starts now shows as failed on the chapter.

## [1.1.0] - 2026-12-11

### Added

- `identify_client` extension metadata: requests to the source's domain, covers and page images
  included, carry Kani's own User-Agent instead of the emulated browser's. For sources that
  challenge browsers but serve declared clients, such as MangaDex's proof-of-work wall.

## [1.0.0] - 2026-10-22

The first stable release. From here, the extension interface (WIT world, extraction DSL, YAML
schema and host version gate) changes only additively within 1.x, as set out in
[Extension ABI Stability](docs/docs/extension-authoring/stability.md). REST operations marked
`stable` keep their shape within 1.x, as set out in
[API Stability](docs/docs/developer/api-stability.md). Extensions built for rc.5 run unchanged.

### Fixed

- Finishing a chapter in paged mode by paging past the last page saved it as unread on page 0, so
  the chapter showed as unread and reopened at its old position. It is now marked read, and the
  manga page opens only after that is saved.
- A repository added before rc.5 had no stored index signature, so listing or installing from it
  failed with "refresh the repository", and the repository view offered no way to refresh. Kani
  now fetches and verifies the signature itself. A repository whose index does not verify is
  still refused.

## [1.0.0-rc.5] - 2026-09-29

### Changed

- **WASM extensions must be rebuilt.** The extraction blueprint format is now version 7, which adds
  request bodies, and this release reads version 7 only. An extension built for rc.4 or earlier is
  refused at install, reload and startup with a "rebuild it with a matching kani-cli" message. The
  official repository publishes rebuilt versions alongside this release. YAML extensions are
  unaffected.
- YAML extensions are validated strictly before 1.0 fixes the format. A misspelt or unknown key is
  now an error naming the key and its line instead of being ignored. Also refused:
  - arithmetic in request templates, such as `$page$+1`;
  - `pagination`, `has_next_page` or `total_pages` on `manga_details` or `pages`;
  - required fields marked `optional`;
  - unusable `id_encoding` declarations;
  - element-only DSL methods called on values known not to be elements;
  - SVG icons;
  - non-http(s) URLs;
  - script names that are not plain identifiers.
- Omitting `has_next_page` now means there is no next page unless `total_pages` or native
  pagination shows one, and a page with no rows never has a next page.
- Every source operation has one budget: 128 requests, 64 MiB read and 120 s by default, up to
  1024, 256 MiB and 600 s when an extension declares more. Pagination, sub-fetches, hook retries and
  browser captures all count against it. Running out fails the operation instead of returning rows
  with fields silently missing.
- A page whose image transform cannot be applied now fails, rather than being saved or shown
  scrambled.
- Browser endpoints, and hook and WASM browser captures, no longer auto-scroll unless asked to.
- Repository indexes are re-verified against the pinned maintainer key on list, install and
  refresh, not only when first added.

### Added

- `kani-cli check`, which checks a `.yaml` or `.wasm` extension the way the server does at install.
- Request bodies for YAML endpoints (`body: {type: json | form | raw}`), sent identically by both
  backends.
- Cursor pagination for JSON YAML endpoints.
- `$sort$` in `chapter_list` requests, so a chosen chapter sort reaches the source.
- Administrators can grant one source named private-network hosts.

### Fixed

- A declared `total_pages` was never evaluated, so sources such as comix never reported a page
  count. The count is now restated in the client's page size, and exact once the last chunk is
  fetched. Rows left in a short final chunk are offered as a next page instead of being lost.
- A cursor-paginated source returned page 1 for every page.
- Interpreted and compiled YAML sources disagreed on chapter-list pagination, `get_url` for
  composite ids, and path and query encoding.
- `$placeholders$` in request headers were sent literally. They are now filled like routes, and a
  value containing a line break fails the request.
- An install interrupted by a crash or power loss could leave two artifacts or none. Installs are
  now journaled and finish or roll back at the next start.
- Deduplication dropped every row with a null key after the first.
- An unparseable RFC 3339 date became an error instead of null.
- A sub-fetch returning an error status was treated as an empty result.
- The image proxy now retries Cloudflare origin errors 522 and 523.

## [1.0.0-rc.4] - 2026-09-23

### Fixed

- The library repeated the same titles forever when scrolled on Chrome for Android. The
  pull-to-refresh gesture fired on every upward scroll, so a momentum flick re-requested the
  current page and appended it again.
- Pages looked cut off at the bottom on Android. The app sized itself to the viewport with the
  URL bar hidden, so its last rows sat below the visible area.
- Nineteen layout defects between 320px and 430px, all found by driving 23 routes at five
  viewports. Most were in shared chrome rather than individual pages: the degraded-state banner
  could not be dismissed at 320px and filled half the screen; no page reserved a gutter above the
  bottom navigation; empty states ran edge to edge; the page title was squeezed out of the header
  and phones had no back control; the "Danger zone" tab was unreachable; the log, webhook and
  account tables overflowed sideways; the Most Read Manga chart cut off its labels.
- Controls below the 40px touch floor across the header, reader, sheets, panels and settings. A
  checkbox is still drawn at its usual size; only the area your finger has to hit grew.
- Expanding a manga's description hid every fact about it — author, status, tags — to save three
  pixels, and scrolled the cover and buttons off the top.
- Pull-to-refresh gave no sign it was working. It now shows a spinner while refreshing and says
  "Updated" when it finishes, held long enough to read even when the refresh returns instantly.
  It is limited to the library, where what is being refreshed is unambiguous.
- The sources page's Extensions/Repositories switcher spanned the whole window on a desktop
  rather than heading the sidebar it controls, and the library filter panel opened as a strip
  pinned to the bottom of the window instead of a centred dialogue.
- A stale service worker could keep serving an old app shell and stylesheet after an upgrade, with
  no way out but clearing site data.
- `.unique()` in the extraction DSL removed nothing from values read out of a JSON document, which
  is every JSON source. It compared such values as always-unequal.
- `for_each: deduplicate_by:` in a YAML extension was validated and then ignored, so duplicate rows
  were delivered. It now drops rows repeating a key, keeping the first.
- The extension specification documented a hook cache API that does not exist — `ctx.cache.get(...)`
  throws. The working form is `ctx.cache_get(...)`, and the examples were wrong too.

### Added

- `scripts/verify-desktop-layout.mjs`, a browser check for desktop layout rules, alongside the
  mobile one. Both read their expectations from the app's own sources.

### Changed

- The project moved to the `kani-app` GitHub organisation. Update check, container image path and
  documentation links all point there. `cosign verify` against rc.1, rc.2 and rc.3 images no longer
  passes; those were signed under the old identity.
- `for_each: concurrency:` is removed from the YAML schema. It was validated and never read, so a
  source setting it got the source's `max_concurrent` instead of what it asked for. A source that
  still carries the key keeps working; the key is ignored.
- The extension specification now documents `get_url`, `total_pages`, `auto_scroll`, the whole
  Rhai hook surface including the `bytes_*` and `cache_*` families, and that a `for_each` sub-fetch
  keeps only its first row.

### Removed

- Intel macOS (`x86_64-apple-darwin`) release archives. On an Intel Mac, run the `linux/amd64`
  Docker image or build from source. Apple Silicon, Linux and Windows archives are unchanged.

## [1.0.0-rc.3] - 2026-09-14

### Added

- Bulk migration. Select titles in the library and choose Migrate: pick a target source, review
  the proposed match for each title (or pick another candidate, search again, or skip it), then
  migrate. Each title becomes its own migration job, and a title that fails reports why without
  stopping the rest. Dates in titles are ignored when matching, but sequel numbers are not.
- Filter the library by source. The Library tab on a source's page is removed; old links to it
  open the library with that source filter applied.
- A cover quality setting under Display (Low, Medium, High; High by default). Library covers were
  small and grainy on high-density screens.
- A tile size setting for the library, source browse and search rails. Grids on larger screens
  fit whole tiles to the window instead of scrolling the page.
- Imported Tachiyomi and Mihon manga whose ids a source cannot address are repaired by a
  background queue. Library cards and the manga page show that a title is waiting, and a title
  that cannot be repaired explains why and offers a migrate action.
- Library search shows which field a result matched on when it was not the title.
- Library cards show the orphaned badge.
- A manga's refresh action has its own row on the manga page instead of sitting in a dialogue.
- Chapter lists show page numbers for sources that return the whole list at once, and for MangaDex
  (extension 0.1.1).
- `kani-cli repl request` prints the request an endpoint would send — route, filter defaults,
  pagination offset and queries — without sending it. `repl record` applies filter defaults, and
  `repl test` and `repl replay` run the real evaluator.
- YAML extension hooks can read and rewrite response bodies, read and set query parameters, call
  shared `scripts.pure` functions, and use byte primitives (base64url, UTF-8 and keyed substitution)
  that run natively.

### Changed

- Browsing sources is faster. Cached covers no longer wait on the per-host throttle, proxied cover
  URLs no longer change every hour (so the browser can keep them), and image requests no longer
  each write to the session table.
- Phones always use infinite scroll for the library, source browse and chapter lists, and the
  Pagination settings are hidden there.
- Global search keeps every source's rail the same height, including sources that found nothing,
  places the scrollbar under the covers, and no longer scrolls the whole page sideways. A source
  that timed out says so and offers a retry instead of reporting no matches.
- The sources page and a source's page share one header.
- Loading more titles in a source list shows placeholder cards inside the grid.
- Page transitions fade faster.
- Scheduled backups default to a `backups` directory next to the database.
- Tachiyomi and Mihon imports match sources by the source list the backup itself carries, as well
  as by declared Mihon ids. Importing chapter progress now overwrites existing progress, and
  progress for a manga whose chapters are not listed yet is applied once they are.
- Duplicate warnings no longer flag a numbered sequel as a duplicate of the original series.
- The bundled solver's port is no longer published to the host in `docker-compose.yml`; only the
  Kani container can reach it.
- Dependencies are updated to their latest patch releases, including wasmtime 46.0.3, axum 0.8.9,
  reqwest 0.13.4 and serde 1.0.229, alongside arc-swap 1.9.2, bytes 1.12.1, regex 1.13.1 and insta
  1.48.0.

### Fixed

- Opening an undownloaded chapter showed "No pages found" once its download finished, until the
  page was refreshed.
- Importing a backup that names a manga already in the trash reported it as imported even though
  it stayed hidden. The import now reports it separately and leaves the trash untouched.
- Uploading an extension or a cover, previewing or importing a Tachiyomi backup, and previewing or
  restoring a Kani backup were rejected by CSRF protection.
- Statistics charts did not load in release builds.
- Onboarding showed the sidebar and bottom navigation, and finishing it through "browse sources"
  did not mark first-run setup complete.
- Some dropdowns, including the library filters and display menus and the jobs filter, did not
  open in production builds.
- A source installed from a repository, or a change to a source's preferences, did not appear
  until the page was reloaded.
- Source health counted configuration reads as source calls, so error counts were misleading.
- Browser-backed sources returned their own page size instead of the number of titles requested.
- Paginated YAML sources showed a single page because their total page count was dropped.
- Chapter selection could be opened by long-pressing a chapter of a manga not in the library.
- Holding a chapter row left a focus ring stuck on the first row.
- In infinite scroll, the library's category tabs collapsed under the filter bar; long category
  names also wrapped instead of scrolling.
- The library grid ran off the side of the screen on phones.
- The continue-reading shelf query was slow on large libraries.
- The migration dialogue always reported zero chapters migrated, and reported failure to a user
  without job administration rights even when the migration succeeded.
- Four-digit page numbers overflowed their pagination buttons.

## [1.0.0-rc.2] - 2026-09-03

### Fixed

- The container failed to boot against a freshly created bind mount for `/data` or `/library`:
  Docker creates the host directory owned by root, and the `kani` user (a fixed UID/GID 1000,
  with no `PUID`/`PGID` remapping) couldn't write to it. The container now starts as root,
  chowns both mount roots, and drops to the unprivileged `kani` user via `setpriv` before
  running Kani itself.

## [1.0.0-rc.1] - 2026-09-02

Release candidate. Soaking as the daily driver before tagging `v1.0.0`.

### Removed

- Kani no longer runs its own browser. Browser capture happens in the configured solver, so the
  `KANI_BROWSER_ENABLED`, `CHROMIUM_PATH`, and `BROWSER_IDLE_TIMEOUT_MS` environment variables are
  gone, along with the `kani_browser_reuses_total`, `kani_browser_recovery_launches_total`,
  `kani_browser_challenges_total`, and `kani_browser_page_close_timeouts_total` metrics. Dashboards
  referencing those series need updating; `kani_browser_solver_*` remains and now covers every
  capture.

### Changed

- The migration history is consolidated into a single baseline. An existing database that has
  applied every prior migration is adopted automatically at startup and nothing else changes. One
  whose history is incomplete — an upgrade interrupted part-way, or a migration recorded as failed
  — now stops with an error naming the offending version instead of proceeding against a schema it
  cannot verify. Restore a backup taken before the interrupted upgrade and start again.
- `kani-cli rollback` is renamed `kani-cli backup-verify`. Its behaviour is unchanged: it checks
  whether a backup archive can be restored onto this build and performs no restore itself. The
  name is freed for a command that actually rolls back, which needs the deferred `kani-cli` async
  restructure.

## [0.9.0] - 2026-07-21

Pre-1.0 stabilisation release focused on release processes, observability, and data safety.

### Added

- Structured JSON logging via `KANI_LOG_FORMAT=json`, and an `x-request-id` trace ID on every
  response (echoed back when supplied) that also appears in log lines and error toasts.
- Slow SQL statement logging, tunable with `KANI_SLOW_QUERY_THRESHOLD_MS`.
- Prometheus metrics at `/metrics`, requiring an API token scoped to `metrics:read`.
- Diagnostics admin page: version, uptime, database and disk usage, jobs, extension load state,
  browser runtime, circuit breakers and proxy bandwidth.
- Downloadable support bundle with redacted settings, schema and recent logs.
- Daily update check with a dismissible banner, toggleable in Settings → Advanced.
- `kani-cli rollback <backup.zip>` verifies a backup archive can be restored onto this build.
- `/healthz` and `/readyz` aliases for the existing health probes.

### Fixed

- Download retries: `ExtensionErrorKind` is preserved through the download pipeline, so transient
  source failures are retried with backoff instead of being treated as permanent.
