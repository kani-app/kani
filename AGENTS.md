# AGENTS.md

## Tool stack

Query Codegraph before reading source files:

- Understanding an area or feature → `codegraph_context`, then one `codegraph_explore`
- Discovery (find a function/type/struct/route) → `codegraph_search`
- Tracing how X reaches Y → `codegraph_trace`; direct callers/callees → `codegraph_callers` /
  `codegraph_callees`
- Before touching the WIT interface, `MangaExtension` trait, or `AppService` → `codegraph_impact`
- Directory overview → `codegraph_files`

From a session rooted above this repository, pass its absolute path as `projectPath`.

Only `Read` a file immediately before editing it, not for discovery.

After a `git pull`, branch switch, or rebase, run `codegraph_status`. Read files marked as stale
directly.

RTK compresses Bash output. Do not re-read or expand it. Prefer `cargo test`, `cargo build`,
`cargo clippy`, `git log`, and `git diff`.

---

## Branching strategy

Permanent branches: `main` (stable releases) and `develop` (integration).

- Branch off `develop`: `git checkout -b feature/<short-name> develop`
- One branch per feature or tightly related change; split if concerns diverge.
- Merge (via PR) into `develop` before starting the next feature.
- `main` is only updated by merging `develop` at release points. Never commit directly to `main` or
  `develop`.

---

## Setup (first time only)

```bash
cargo run -p kani-cli -- setup   # fetch JS vendors + Tailwind CLI + configure git hooks
```

---

## Commands

**Build:**

```bash
cargo build --release
```

**Test** (omit `--workspace` — extension crates can't compile native; `default-members` excludes
them):

```bash
cargo test
cargo test -p kani-core <test_name>          # single test
cargo test -p kani-app --lib                 # lib only, skips DB-backed integration tests
```

**Lint** (`unwrap_used` is denied workspace-wide — use `?`, `unwrap_or`, `expect`, or match):

```bash
cargo clippy
```

**Build a WASM extension** (use `kani-cli`, not `cargo build -p` directly):

```bash
cargo run -p kani-cli -- build kani-example                        # in-tree example
cargo run -p kani-cli -- build kani-weebcentral --ext-dir ../kani-extensions   # sibling repo
cargo run -p kani-cli -- build --all               # all extensions (skips kani-example, kani-test-abi)
```

Output: `wasm_sources/<name>.wasm`. Pipeline: `wasm32-unknown-unknown` → `wasm-opt` → WASM Component
via `wasm-tools`.

**YAML extension authoring** (declarative, no raw Rust required):

```bash
cargo run -p kani-cli -- new my-source          # scaffold
cargo run -p kani-cli -- validate my-source.yaml
cargo run -p kani-cli -- generate my-source.yaml
```

**[`SPECIFICATION.md`](SPECIFICATION.md) is the reference for YAML extensions** — read it before
authoring or changing one, rather than inferring behaviour from the evaluator. It covers the
endpoint schema, the DSL, pagination (§3.3), filters, and the Rhai hook tier. Points that have
already been got wrong by reading implementation instead:

- `pagination:` works on **both** browser and route endpoints — the route path applies it in
  `extract_json_paginated`, one layer below `make_request`. Use it when the source has a fixed chunk
  size; use `$page$` / `$page_size$` in `queries` only when the source accepts arbitrary page sizes.

Schema types live in `kani-yaml/src/yaml/schema.rs`. Prefer YAML over Rust for new simple sources.

**Full `kani-cli` command set** (`cargo run -p kani-cli -- <cmd> --help` for each):

| Command | Purpose |
|---|---|
| `new` | Scaffold an extension (YAML, or `--rust` for a WASM crate) |
| `validate` | Schema-check a YAML extension. Compiles hook Rhai for syntax only — with a bare engine, so it does not prove host functions resolve |
| `check` | Check a `.yaml` or `.wasm` extension the way the server does at install: validation, WIT linking, id, `min_kani_version`, blueprint schema, capabilities. Also compiles hooks on the real engine and reports calls to functions nothing defines. Does not check property access |
| `generate` | Generate Rust source from a YAML extension |
| `build` | Compile extension(s) to WASM |
| `repl inspect` | Structured summary of endpoints, fields, filters |
| `repl request` | Resolve an endpoint's request and print it — route, filter defaults, pagination offset, queries — **sending nothing**. `--filter k=v` overrides a filter; `--with-hooks` also runs `pre_request` and shows the URL that reaches the wire |
| `repl explain` | Parse a DSL expression and print its evaluation trace |
| `repl record` | Live request through the real request pipeline (`fetch_body`), saved as a HAR. Applies filter defaults and pagination via the same resolver as `repl request`, so the two cannot disagree. Hooks run, so the recorded body is post-`on_status`. Set `KANI_SOLVER_URL` for sources whose hooks need the browser |
| `repl test` | Assert an endpoint's row count against a HAR. Runs the real evaluator: container, field expressions, bindings, scalars and id encoding |
| `repl replay` | Diff full endpoint output against expected JSON. Same evaluator as `test`; pass an empty `{"rows":[],"scalars":{}}` to dump the actual rows |
| `publish` | Sign an extension and add it to a local repo (step 1 of `kani-repo/deploy.sh`) |
| `repo` | Manage a local extension repository |
| `keygen` | Generate an Ed25519 author keypair |
| `lint` | Run clippy, machete, deny and fmt in sequence |
| `setup` / `css` / `icons` | Build tooling: vendor fetch, Tailwind, PWA icons |
| `archive-verify` / `backup-verify` | Re-verify an export or backup without a running Kani |
| `quality` / `probe` / `phash-compare` / `manifest` | CBZ and image diagnostics |
| `dsl` | Parse a DSL expression and print the Expr AST |

`repl record` + `repl test` together exercise everything a source does except the network itself —
signing hooks, response decoding, extraction and id encoding — so prefer them over deploying to find
out. `repl request` is the cheapest check of all: it resolves filters, defaults and pagination
without touching the network, so a wrong wire shape shows up in one command. Note `record` still
captures a single native chunk, so multi-chunk paging is only exercised against a live source.

Publishing to the live repo is two steps: `./deploy.sh publish <file>` then `./deploy.sh deploy` in
`kani-repo`. `kani-cli publish` alone only stages into the local `repo/`.

**CSS:**

```bash
cargo run -p kani-cli -- css          # dev
cargo run -p kani-cli -- css --watch
cargo run -p kani-cli -- css --prod   # minified
```

**Audit design-token usage:**

```bash
node scripts/audit-tokens.mjs --check --max 0
```

This command rejects colour literals in `static/js` outside the `@theme` block in
`static/css/app.css`. CI permits no violations. Mark intentional literals, such as the reader's
black background or source values in `theme.js`, with a trailing `// audit-ignore` directive.

**After schema changes:**

```bash
cargo sqlx prepare --workspace -- --all-targets --tests
```

Commits query metadata to `.sqlx/`. Use `SQLX_OFFLINE=true` when building without a live DB.

**After dependency changes:**

```bash
cargo hakari generate && cargo hakari manage-deps
```

Keeps `workspace-hack` pinning one feature set for every native crate. CI fails when it is stale.

---

## Docker

```bash
docker compose up --build
```

Port **8242**. Volumes: `/data` (SQLite + WASM), `/library` (covers + chapters). Key env vars:
`KANI_BIND`, `KANI_SECURE_COOKIES`, `KANI_CORS_ORIGIN`, `RUST_LOG`, `KANI_SECRET_KEY`. Exit code
**42** = restart request.

---

## Architecture

Kani is a self-hosted manga library server with a WASM extension system for content sources.

| Crate | Role |
|---|---|
| `kani-core` | WASM runtime, host ABI, extraction engine, CBZ/ComicInfo, downloader, V8 subprocess |
| `kani-shared` | Shared types and traits for both host and guest |
| `kani-app` | Business logic: library, chapters, downloads, trackers, categories, scanlators, OPDS, email, webhooks, backup/restore, import, dedup, audit, export, encryption, preferences, settings, stats |
| `kani-web` | Axum HTTP server, REST API, RBAC auth, frontend serving |
| `kani-yaml` | Declarative extension schema, DSL parser, validation, and interpreted model |
| `kani-cli` | Extension tooling: codegen, build orchestration, signing, CSS/icon/setup |
| `kani-lease` | Lease/drain primitive behind source hot-swap |
| `kani-shared-test` | Shared test support: `test_service()`, seed helpers, local HTTP origins |
| `kani-extensions/*` | In-tree example and test extensions; published ones live in `../kani-extensions` |

`docs/docs/developer/crate-map.md` has the dependency direction between crates.

### WIT interface (`kani-core/wit/kani.wit`)

Extensions are WASM Components built against the `kani-extension` WIT world. The host provides
`http`, `html`, `json`, `utility`, `prefs`, `extraction`, `cache`, and `scripting` imports. Host
functions are asynchronous; Wasmtime suspends the fiber while guests call them synchronously. Guests
export `manga-provider`. Its methods are synchronous except `get-chapter-list-stream`, an
`async func(...) -> stream<chapter-info>` implemented by default over `get-chapter-list`. The ABI is
tested in `kani-core/tests/wasm_abi.rs`, but production code uses per-page polling because current
extensions are page-granular. Add host-to-guest streaming only if a source requires sub-page
delivery.

All cross-boundary values are opaque integer handles allocated on the host: `doc-handle` (parsed
HTML), `list-handle` (element list), `json-handle` (JSON value tree). Handles freed explicitly; RAII
wrappers in `kani-shared/src/host_abi.rs` (`HtmlDocument`, `JsonHandle`) handle this automatically.

### Declarative extraction (`kani-shared/src/ast.rs`, `kani-core/src/evaluator/`)

For efficient extraction, a guest submits one `Blueprint` instead of making repeated DOM calls
across the FFI boundary. The host evaluates the blueprint natively.

- **`Expr`** — DSL AST, ~75 variants covering DOM queries, string ops, JSON navigation, control
  flow, list ops.
- **`Blueprint`** — container selector + field definitions + optional bindings + scalars.
- **`BlueprintBuilder`** — fluent builder; all methods `#[inline]`, zero-cost.
- **Evaluators** — `html_eval.rs` and `json_eval.rs`. Return `{ "rows": [...], "scalars": {...} }`.
- **Serialization** — `postcard` for the FFI call. `build()` → `Blueprint`; `to_bytes()` serializes.
- **`JsonHandle` accessors** — `rows_len()`, `rows_get(i)`, `rows_iter()`;
  `get_scalar_bool/str/i64(name)`; `get_array_of_strings(ptr)`.

Preferences injected into the evaluator environment as `$pref:key` — use `Expr::pref("key")` in DSL.

### Extension pattern (`kani-shared/src/lib.rs`, `kani-shared/src/host_abi.rs`)

Every extension implements:

1. `MangaExtension` trait — the actual logic.
2. `Guest` trait (WIT binding) — thin delegation via a `OnceLock<T>` singleton.

Use `extract::html(doc_handle, &blueprint)` / `extract::json(handle, &blueprint)` from
`kani_shared::host_abi::extract`. Attach HTTP requests via `.request(HttpRequest::get(...))` to
avoid a separate `send_html()` call. Return type: `ExtensionResult<T>` =
`Result<T, ExtensionError>`.

### Auth and permissions (`kani-app/src/permissions.rs`, `kani-web/src/auth.rs`)

Role-based access control. Permissions are `resource:action` strings (e.g. `library:view`,
`source:install`, `admin:manage`). Each REST handler declares its required permission via the
`AuthRequirement` trait; `auth_guard` middleware enforces it.

### AppService (`kani-app/src/service/mod.rs`)

Central handle passed through the app. Holds: write and read `SqlitePool`s, `WasmRuntime`,
`SourceRegistry`, cached `Settings`, `DownloaderManager`, two `SmartClient`s (extraction and image
proxy), SSE broadcast channel, `JobManager`, `TrackerRegistry`, `EmailService`, optional
`CredentialCipher`, `DegradationRegistry`, `WebhookService`. `kani-web` owns the HTTP layer and
delegates business logic to `AppService`; `kani-web/src/auth.rs` and a few handlers still query
SQLite directly.

### Background work (`kani-app/src/jobs/`)

Use the `BackgroundJob` framework (`jobs/framework.rs`) or a `RecurringJobKind` variant
(`jobs/recurring.rs`) for work that outlives a request, requires retries or UI tracking, or needs
per-key deduplication or concurrency control. See the `manga_id` submit guard in
`jobs/thumbnail.rs`. Reserve `tokio::spawn` for request-scoped side effects. Handle new recurring
work in `recurring.rs::run_kind` and register it with the `AppService` job registry
(`service/mod.rs`).

### Settings vs. env vars

Store runtime-tunable behaviour in the `Settings` singleton row
(`kani-app/src/service/settings.rs`). Add settings through: struct field → migration → `kani-shared`
types → `AppSettings` → `update_settings` match arm → frontend → test → `cargo sqlx prepare`. Keep
secrets (`KANI_SECRET_KEY*`, `*_CLIENT_SECRET`, `KANI_PROXY_SECRET`) and startup configuration
(`KANI_BIND`, `KANI_DATA_DIR`, `KANI_SECURE_COOKIES`, pool sizes) in environment variables.
Maintenance settings cover retention, disk warnings, and thumbnail formats; Security settings cover
rate limits and session timeout. Session-timeout changes take effect after restart.

### Frontend (`static/`)

Vanilla JS SPA. Source in `static/js/`; esbuild bundles into `static/js/dist/`. **Always edit source
files, never `dist/`.**

Key infrastructure: `api.js` (HTTP client), `router.js` (SPA routing), `session.js` (auth/session
atoms) + `cache.js` (server-cache atoms) — `sse.js` (SSE), `theme.js` (built-in themes plus multiple
named custom themes, paired with `components/theme-editor.js`). Components in
`static/js/components/`, pages in `static/js/pages/`. Shared hooks in `static/js/hooks/`
(`use-busy.js`, `use-sse.js`, `use-bulk-select.js`). Toasts come from `components/toast.js`, not a
hook.

**Before writing new UI, check `static/js/components/`** — ready-made components exist for almost
every common pattern (empty states, errors, list items, icons, toasts, modals, pagination, filters,
master-detail, skeletons, sortable lists, breadcrumbs, etc.). Use `codegraph_search` to find the
right one. Do not duplicate component logic inline — extract to a component file if a pattern is
used more than once. There is exactly one dialog implementation: `components/modal.js`
(`showConfirm`/`showAlert`).

Settings pages: use the shared Preact components from `static/js/pages/settings/_shared.js`
(`SettingsGroup`, `SettingsRow`, `ToggleRow`, `NumberRow`, `SelectRow`).

**i18n:** All user-visible strings use `t("key")` from `static/js/i18n.js` — inline literals are not
permitted. Add the key and its English value to the flat, default-exported object in
`static/locales/en.js` (`i18n.js` itself is just the lookup/interpolation helper — it does not hold
the catalog). CI (`scripts/check-i18n-keys.js`) fails the build on any `t()` call referencing an
undefined key. Intentional exceptions: `pages/admin/ui-showcase.js` (dev-only, admin-gated component
demo — its labels are demo content, not product copy) and `console.*` diagnostics.

**No subtitles.** Do not add a line under a heading, a setting, a button, a table, or an empty
state's title that explains it, says how a value was obtained, or reassures ("Measured from a sample
of pages", "Your copy stays until the new one has arrived"). They crowd the screen, on a phone most
of all. If a control needs explaining, fix its label, its position, or its default. Do not move the
text to a tooltip instead. Other text may stay when people need it: status, errors with their
reason, and a warning that an action cannot be undone.

**Rendering style:** new components are Preact/htm. Vanilla DOM is limited to a short, documented
list of escape hatches — don't add to it without reason:

- `components/tooltip.js`, skeleton loaders, the stats-widget imperative contract.
- `pages/reader.js` and `pages/reader/` — performance-sensitive manual DOM/canvas management;
  deferred indefinitely.
- The big page shells (`pages/manga-details.js`, `pages/library.js`, `pages/source-details.js`)
  remain vanilla hosts of Preact islands — that's island architecture, not a policy violation. A
  page hosting Preact islands is fine; a component mixing `document.createElement`/`innerHTML` and
  `htm` render calls within its own body is not.

Never mix both styles inside a single component's own render path.

**Async feedback contract:**

- Synchronous / instant → update inline; no toast needed.
- Async, result visible in UI → disable submit before `await`, re-enable in `finally` — use
  `useBusy` (`static/js/hooks/use-busy.js`) in Preact or `withBusy` (`static/js/utils.js`) in
  vanilla code rather than hand-rolling the disable/restore logic; show inline error on failure.
- Async, result not visible → success toast on completion; `showApiError(e)` on failure.
- Destructive actions → `showConfirm` before the request; disable trigger while in flight.

**Design tokens** live in the `@theme` block of `static/css/app.css`. Never hard-code colors, radii,
shadows, z-indices, or motion values in JS or CSS. Runtime-dynamic values (progress widths,
positions from `getBoundingClientRect`) may use inline `style` with CSS custom property references.

**Design identity: "ink and stamp."** See `docs/docs/developer/design-system.md`. Use a
near-monochrome palette and reserve the vermilion accent for one primary action per view. Do not use
red decoratively or for destructive actions. Prefer typographic hierarchy to additional boxes and
borders.

Repeated row actions, including install and save controls, use `btn-secondary`, never `btn-primary`.
Reserve the accent fill for the view's main action or a dialog's confirm action. Form triggers and
close actions are not primary.

**Before building a widget, search `static/js/components/`.** Most components provide Preact and
imperative variants in one file, such as `Tabs`/`renderTabs`, `Pagination`/`renderPagination`, and
`EmptyState`/`createEmptyState`.

**Dates crossing the API boundary:** `time`'s default serde emits `OffsetDateTime` as a JSON
_array_, which `new Date()` cannot parse — annotate with `#[serde(with = "time::serde::rfc3339")]`.
Also check the column is actually selected; a missing `created_at` in the query and a malformed one
look identical in the UI.

---

## Code comments

**Never add comments unless explicitly asked to.** Write the code without explanatory comments by
default; rely on clear naming and structure instead. This applies to all comments — inline, block,
and doc comments — and to both new code and edits.

Without explicit instructions, preserve existing comments and add only comments required by file
conventions, such as doctests, `SAFETY:` notes, or `#[allow(...)]` justifications. If another
comment appears necessary, omit it and mention the need to the user.

**[`COMMENT_STYLE.md`](COMMENT_STYLE.md) is binding for every comment you write or edit** — read it
before touching one. It governs classification (keep / encode / extract / delete), which
declarations need documentation, and the required forms. Points that are easy to get wrong:

- Ordinary prose comments are capped at **three physical lines and 100 columns**.
- Every `unsafe` block needs a `SAFETY:` note — uppercase — stating the **invariant, not
  confidence**. Do not assert a guarantee the code does not provide.
- Measurements, toolchain behaviour, failure signatures, ordering traps, and operational decisions
  go in the [engineering-constraints register](docs/docs/developer/engineering-constraints.md), not
  in a comment. Record constraint, evidence, consequence, enforcement, and revalidation trigger.
- History does not belong in source. No narration, no restating names, no recounting what a line
  replaced.
- In workflows and scripts, name the step clearly and comment only shell-portability, security,
  external-tool, artifact-lifecycle, or cross-job data-flow constraints.

`scripts/check-comment-style.mjs` enforces a subset (prose-block length, dividers, planning labels,
untracked debt markers, durable-knowledge phrasing, line length) and is CI-gated by
`.github/workflows/comment-style.yml`. Run it before committing; a clean scan is necessary, not
sufficient — the semantic rules above are not machine-checked.

---

## Verification rules

These come from a pre-1.0 sweep in which the assistant repeatedly reported work as verified when it
was not. Each rule names the failure that produced it. They are not style preferences; breaking one
has already shipped a false "clean" to this repo.

**Assert on exit codes, never on grep output.** `cmd | grep -E "^error"; echo OK` prints OK whatever
`cmd` returned, because the echo is a separate statement. Clippy failed on `kani-cli` for several
commits while being reported clean this way. Write `cmd > /dev/null 2>&1; echo "exit=$?"` and read
the number.

**Count a lint's population with a run that does not deny.** `-D warnings` turns the first crate's
findings into errors and aborts before the rest are analysed. The same backlog measured 304, then
23, then 0, then 330; only the plain `cargo clippy` run was right.

**A scanner over source must understand strings and comments, and must be tried on a known case
before its output is believed.** Four separate detectors in that sweep produced confident nonsense:
`//.*` ate the `//` in `https://` and reported distinct tests as duplicates; a brace matcher started
counting at `${` inside a template literal and corrupted five JS files; a CSS regex using `[^}]*`
broke on nesting; a brace matcher that did not skip string literals reported 129 assertion-free
tests where the real count was zero.

**The compiler decides reachability, not grep.** A name scan misses `$crate::` paths inside exported
macros, types reached only through a public field, callers behind `#[cfg]`, and consumers outside
the workspace — `kani-shared` is the guest ABI for `../kani-extensions`, whose YAML sources are
generated at build time and contain no identifiers to grep. Narrow visibility by applying the change
and letting the build reject what it needs.

**A test proves nothing until it has been seen to fail.** Thirty-one tests in this repo passed for
months while executing nothing, and `repo_add_rejects_tampered_artifact` passed with signature
verification deleted. Break the code the test claims to cover, watch it fail, restore. This is
required for new tests and for any test whose subject you changed.

**"Dead" is a claim about reachability, not about reference count.** In that sweep two of eight
"dead" items were live through `#[cfg(any(test, feature = "test-util"))]` callers, and two more were
finished features nobody had wired: `remap_progress` and the `TRACKER_CREDENTIALS` degradation.
Triage every candidate as dead / unwired / escalate, and escalate whenever deletion would remove
capability rather than residue.

**Re-verify a recorded claim before acting on it.** Register and plan entries decay. In one pass
`browser_idle_timeout_s` was documented dead and was live; "dead job kinds" numbered zero; a "CI
runs on every push" correction was already correct; "~10 gitignore relics" was four.

**Quote only what a tool printed.** Commit hashes, counts and test totals stated from memory have
been wrong in this repo, including fabricated hashes. If it was not in the output, do not state it.

**Carry state in files, not in the conversation.** `cd` persists between shell calls and has already
sent a command at the wrong repository. Long tasks lose items: keep the deliverable list in the plan
or register and re-read it, rather than tracking it in the reply.

## Testing

Write tests with new logic. Each change should pass `cargo clippy --locked --no-deps -- -D warnings`
and `cargo nextest run`. Do not add `--workspace`: `kani-extensions/*` are WASM-only and excluded by
`default-members`.

| Kind | Location | When |
|---|---|---|
| Unit (pure, no I/O) | `#[cfg(test)] mod tests` in source file | Default for any new pure function |
| Integration (DB-backed) | `kani-app/tests/<area>_tests.rs` | New service methods touching SQLite |
| REST API | `kani-web/tests/<area>_api_tests.rs` | New HTTP endpoints |
| CLI / codegen | `kani-cli/tests/` | YAML rules, DSL changes, codegen output |

**Trace every signal to its rendered output.** For any produced value, verify the complete path:
computed → stored → selected → serialised → rendered. Identify the file for each stage. Document
deliberately deferred stages in the commit.

**Rules:**

- **Test displaced behaviour as well as new behaviour.** Before changing a shared read path, stored
  value, or middleware position, identify affected write, rename, delete, retry, migration, and
  re-download paths. Add a regression test for each applicable path.
- Every new pure function: at least one happy-path test and one edge/error test.
- New service methods taking `SqlitePool` or `&AppService`: integration test using
  `common::test_service()`.
- New REST endpoints: test triplet (200 authed, 401 unauthed, 4xx invalid). Use
  `common::test_state()` + `common::build_test_app()` + `common::create_admin()` from
  `kani-web/tests/common/mod.rs`.
- **A rejection test must assert why.** `assert!(x.is_err())` proves only that something objected.
  When the fixture is corrupted or malformed, parsing usually objects before the check the test is
  named after ever runs, and the test passes with that check deleted. Tamper so only the check under
  test can catch it, or assert on the error text. `is_err()` alone is fine only when the function
  has one plausible failure mode.
- **Consolidate before adding.** A test that differs from its neighbours only in a route, an id, or
  an expected status belongs in a harness driven from the app's own definitions, not in a function
  of its own. Use `common::admin_app()` for the standard preamble and
  `common::seed_manga_with_chapter` / `insert_source` / `insert_manga` / `insert_chapter` for
  fixtures rather than a local copy.
- **The triplet is a floor, not the test.** The success case must additionally assert something the
  handler produced — a field in the response body, or the row it should have written. A test whose
  only assertion is a status code proves the route is mounted and the guard let the caller through;
  it cannot fail when the endpoint returns the wrong records, an empty list, or another user's data.
  Refusal cases (401/403/404) are exempt: there the status _is_ the behaviour.
  `scripts/check-test-assertions.mjs` enforces this.
- In `kani-app` and `kani-web`, a new test file needs a `mod <file>;` line in `tests/main.rs` and
  uses `use crate::common;`. A test fails if a file is not listed. Test files elsewhere start with
  `#![allow(clippy::unwrap_used)]`.
- Snapshots (insta): commit `.snap` files; never commit `.snap.new`.

**CI** (`.github/workflows/ci.yml`): fmt, `cargo clippy --locked --no-deps -- -D warnings`,
`cargo nextest run --locked --profile ci`, `cargo sqlx prepare --check`, the JS unit tests and audit
scripts, and a strict docs build, on every pull request into `develop` or `main`. There is no `push`
trigger; jobs are path-filtered, so a change touching no Rust skips the Rust jobs entirely. The
Playwright layout and permission scripts are local-only and never run in CI.
