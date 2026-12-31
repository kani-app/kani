# Extension Authoring Quickstart

This walkthrough creates a declarative YAML source, records one real response as a local fixture,
tests extraction against that fixture, and optionally builds a WASM component. Kani installs and
publishes YAML extensions as they are, so stop after step 5 unless you want a compiled component. Run
the commands from the Kani repository; if `kani-cli` is installed separately, replace
`cargo run -p kani-cli --` with `kani-cli`.

The YAML workflow is the shortest route to a new source. `kani-cli new my-source --rust` can
instead scaffold a Rust/WASM crate, but that is the advanced path covered by
[Rust extensions](rust-extensions.md).

## 1. Scaffold the extension

```bash
cargo run -p kani-cli -- new my-source
```

This creates `my-source.yaml`. Open it and replace every `TODO`: the base URL, the endpoint routes,
and the containers. Then adjust the fields to the site. Keep the [YAML schema](yaml-schema.md) and
[DSL grammar](dsl-grammar.md) nearby as references rather than trying to define the whole source at
once.

The [`kani-example`](https://github.com/kani-app/kani/tree/develop/kani-extensions/kani-example)
development extension is a useful working implementation to read alongside this walkthrough.

## 2. Validate the YAML

```bash
cargo run -p kani-cli -- validate my-source.yaml
```

Validation checks the schema, required endpoint fields, routes, and DSL expressions before a live
request or build. Fix all reported errors before continuing.

```bash
cargo run -p kani-cli -- check my-source.yaml
```

`check` goes further. It checks the extension the way the server does at install, and compiles any
Rhai hooks on the real engine.

## 3. Record a HAR fixture

Record a real upstream response once so extraction can be tested repeatedly without contacting the
site on every run:

```bash
cargo run -p kani-cli -- repl record my-source.yaml popular --output popular.har
```

The scaffold's `popular` uses the `search` endpoint, so this records a search without a query. The
endpoint may be `popular`, `search`, `manga_details`, `chapter_list`, or `pages`. Add trailing
`key=value` arguments for route placeholders and query parameters:

```bash
cargo run -p kani-cli -- repl record my-source.yaml chapter_list manga_id=abc page=1 --output chapters.har
```

A source that declares `id_encoding` takes the whole ID, as Kani stores it. To try a part on its own, name
it instead, for example `manga.hid=abc` for a route containing `$manga.hid$`.

Preferences have their declared defaults. Set one with `--pref`, and check what will be sent without
sending it:

```bash
cargo run -p kani-cli -- repl request my-source.yaml popular --pref language=fr
```

### Sources that need the browser

A hook that calls `ctx.capture_page_payload` needs a solver. Run Kani's image, published on loopback
only, and point `KANI_SOLVER_URL` at it. The URL must end in `/v1`; without it, the capture fails with
an error that does not name the cause.

```bash
docker run --rm -d -p 127.0.0.1:8191:8191 ghcr.io/kani-app/flaresolverr:latest
export KANI_SOLVER_URL=http://127.0.0.1:8191/v1
cargo run -p kani-cli -- repl record my-source.yaml chapter_list manga_id=abc --output chapters.har
```

Every `repl` command starts with an empty extension cache, so a recorded run always takes the path of
a cache miss.

### Before sharing a fixture

HAR fixtures contain upstream response data. Review them for personal or sensitive information
before committing or sharing them.

## 4. Test extraction locally

Run the endpoint against the fixture and assert its expected row count:

```bash
cargo run -p kani-cli -- repl test my-source.yaml popular.har popular 20
```

The arguments are the YAML file, HAR file, endpoint, and expected row count. The test normally
chooses the successful HAR entry whose URL matches the endpoint route. If the route does not appear
directly in the recorded URL, identify the entry with a URL fragment:

```bash
cargo run -p kani-cli -- repl test my-source.yaml popular.har popular 20 --url-contains /catalog
```

For focused debugging, inspect the extension structure or explain how a single DSL expression is
parsed:

```bash
cargo run -p kani-cli -- repl inspect my-source.yaml
cargo run -p kani-cli -- repl explain 'self.first("h2").text().trim()'
```

See [DSL grammar](dsl-grammar.md) for extraction behavior and [Rhai hooks](rhai-hooks.md) when a
source needs bounded request or response scripting.

## 5. Use it in Kani

Open **Sources**, choose **Add source**, then **Paste YAML**, and paste the whole file. **Upload file** and
**From URL** take the same file. A source with `unrestricted_http: true` stays off until someone approves it.

To change or repair a source, edit the file, repeat step 4, and add it again. Kani replaces the source that
has the same `id`, and keeps its settings and its series. If that source came from a repository, Kani first asks
you to confirm the change of author.

When a source stops working, its settings say what failed last, why, and at which address. Record the
endpoint it names again. A row count of 0 means the site changed its layout: compare the recorded page with
the endpoint's `container` and fields, then correct them.

## 6. Generate the Rust crate (optional)

```bash
cargo run -p kani-cli -- generate my-source.yaml
```

Generation compiles the validated declaration into a generated Rust crate. Continue editing the
YAML and regenerate; do not maintain the generated source as a second implementation. Use
`--force` when intentionally replacing an existing generated crate.

## 7. Build the WASM component (optional)

```bash
cargo run -p kani-cli -- build kani-my-source
```

The build compiles and optimizes the extension, then writes its component to `wasm_sources/`. To
build Kani's development and test extensions, including `kani-example`, run:

```bash
cargo run -p kani-cli -- build --dev
```

`build` looks for extensions in `KANI_EXT_DIR` and writes to `KANI_OUT_DIR` when the matching options
are not given.

Before relying on a host feature, check
[ABI stability](stability.md). When the YAML file or component is ready to distribute, continue with
[Publishing and distribution](publishing.md) for signing and repository setup.
