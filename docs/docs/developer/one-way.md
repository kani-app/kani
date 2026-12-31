# One way to do it

Most of Kani's recurring bugs came from several places doing the same job, each a little differently.
This page names the one place for each job. Use it, or change it for everyone; do not add a second.

| Job | Where it is done | What keeps it so |
|---|---|---|
| Making a source live | `kani-app/src/service/activation.rs`: `prepare`, then `go_live`. Install, update, enable, approve, reload, and startup all use it | `one_way_contract_tests` |
| Whether a source works, and why not | The `source_status` view. Never work it out from other columns | The view is the only definition; `source_status` tests cover each status |
| Whether a series has lost its source | Derived from the source, never stored | No column exists to go stale |
| What a call to a source came back with, for its health | `AppService::record_source_call`. An answer that matched nothing is `ServiceError::NothingMatched`, which is recorded and never cached | `live_source_tests` |
| Removing a series | `kani-app/src/service/library/removal.rs`: `move_to_trash`, then `purge_series`. A merge and the trash use it too. On screen, `trashSeries` in `components/trash-series.js` asks and offers Undo | `one_way_contract_tests`, `removal_tests` |
| A series' title, description, status, tags and people | The views `series`, `series_tags` and `series_people`, which apply a person's edits. The `manga` table is for writing, folder names, and matching against the source | `edits_to_a_series_are_read_from_the_series_view` counts the queries left on the table; `edits_tests` checks every list |
| Which chapter comes next for a person | `resume_points` in `service/library/resume.rs`. The view `allowed_chapters` decides which groups' versions count | `resume_tests` runs one table of states through every place that shows it |
| What is new for a person | The views `followed_series`, `released_chapters` and `new_chapters`, read through `service/library/news.rs`. On screen, `static/js/attention.js` keeps the counts | `every_page_agrees_on_what_is_new_for_each_person` |
| Looking for new chapters | `ScanJob` in `kani-app/src/jobs/scan.rs` for the schedule, one series, a selection and all. It calls `check_manga`, which stores, announces, downloads, and records the result in `series_checks` | `by_hand_and_by_schedule_a_scan_stores_what_happened_to_each_series` |
| Listing series | Leave out the trash with `deleted_at IS NULL`, unless the list is the trash | `a_series_in_the_trash_is_on_no_read_route` calls every read route |
| Recording a finished or failed download | The download job, in `kani-app/src/jobs/download.rs` | Job and restart tests |
| Building a source's request | `kani_yaml::build_request`, for the server and `kani-cli repl`. Placeholders are read only by `template_parts` in `kani-shared/src/request.rs` | `yaml_unification_tests` sends the same requests from both backends |
| The value of a source's preference | `kani_yaml::effective_preferences`: what the user saved, else the declared default | `source_activation_tests` |
| SQL | `kani-app`. Sessions (`kani-web/src/auth.rs`) and rate limits (`rate_limit.rs`) are the exceptions, because they run before a handler does | `one_way_contract_tests` counts the queries left in `kani-web`, and the count may only fall |
| Errors | One `thiserror` enum per crate boundary: `kani_core::Error`, `ServiceError`, `AppError`. A smaller enum is for a caller that acts on the variant. `Result<_, String>` is for text shown to an extension author, and not for services or handlers | Review only: a type alone does not show which case applies |
| Permission checks | `AuthRequirement` on the handler; `hasPermission` hides the control | `permission_guard_contract_tests`, `permission_contract_tests` |
| Data that belongs to one person | A `user_id` column in the key, and every query takes the user | Review, and a test with two users for each feature |
| A new setting | The path under "Settings vs. env vars" in `AGENTS.md`: field, migration, `update_settings`, control on screen | Review only. `job_max_history` and `job_shutdown_timeout_secs` have a column and no way to change them |
| Drawing a page | Preact and htm, with a component from `static/js/components/` | Review only. `accounts`, `global-search`, `onboarding`, `recent-updates`, `stats`, and `admin/logs` still build their page by hand |
| Page title, breadcrumb, and page actions | `setPageHeader` in `components/app-header.js` | The browser test that shared elements stay in place |
| Showing that an action worked | `useBusy` or `withBusy`, then an inline error or `showApiError`. An empty `catch` on something a person asked for is a bug | Review only |
| Following a background job from a page | `jobFinished` and `subscribeJob` in `sse.js`. The request that starts a job never knows its result | The scan and download browser tests |
| Colours, sizes, and motion | Tokens in `static/css/app.css` | `audit-tokens.mjs` |
| Words on screen | `t("key")` and `static/locales/en.js` | `check-i18n-keys.js`, `check-untranslated-strings.js` |
| Tests | The table in [Test conventions](test-conventions.md). A journey across server and page is a browser test | `check-test-assertions.mjs`, and a test that every test file is compiled |

"Review only" means nothing would catch a new exception yet. When one causes a bug, add the check with
the fix.
