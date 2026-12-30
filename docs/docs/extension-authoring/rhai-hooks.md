# Rhai Scripting

Rhai extends YAML sources in two constrained ways:

- Pure functions transform DSL values.
- Request hooks mutate a request or react to the final HTTP status.

Scripts are inline YAML values. The runtime does not load arbitrary `.rhai` files from a sibling
directory.

## Pure functions

Declare functions under `scripts.pure`. Each entry must define a function with the same name as its
key:

```yaml
scripts:
  pure:
    slugify: |
      fn slugify(title) {
        let slug = title.to_lower();
        slug.replace(" ", "-");
        slug
      }

endpoints:
  search:
    fields:
      slug: 'self.first("h2").text().user.slugify()'
```

The value before `.user` is the first argument, followed by any explicit arguments. Called from the
DSL, a pure function accepts and returns strings, integers, numbers, booleans, string lists, or null,
and has no access to the request, preferences, or cache.

The same functions are available inside every hook. A hook may pass `ctx` or `req` to one as an
argument, so shared hook logic belongs here too.

## Request hooks

`pre_request` runs before a request is sent. `on_status` selects a script by exact status, class
such as `5xx`, or `default` after the HTTP client's own retry policy has finished.

Hooks may be top-level or inside an endpoint. Exactly one runs per event: an endpoint's own hook
**replaces** the source-level one. If the source-level hook adds authentication, an endpoint with its
own hook must add it too. Put the shared part in a `scripts.pure` function and call it from both.

```yaml
metadata:
  rate_limit:
    max_hook_requests: 2

cache:
  auth:
    ttl: 3600

pre_request: |
  let token = ctx.cache_get("auth", "token");
  if token != () {
    req.set_header("Authorization", "Bearer " + token);
  }
  proceed()

on_status:
  "401": |
    let token = ctx.cache_get("auth", "pending_token");
    if token == () {
      return fail("auth", "no token to retry with");
    }
    ctx.cache_put("auth", "token", token, 3600);
    retry()
  "5xx": |
    fail("upstream", "service unavailable")

endpoints:
  popular:
    pre_request: |
      req.set_header("X-Endpoint", "popular");
      proceed()
```

## Bindings

| Binding | Availability | Operations |
|---|---|---|
| `req` | Both hook types | Read URL/method and set URL, header, query, or body values |
| `ctx` | Both hook types | Read preferences, use declared cache namespaces, and capture a page in the browser |
| `resp` | `on_status` only | Read `resp.status` and `resp.headers`; read or replace `resp.body` |

The cache methods are on `ctx` itself; there is no `ctx.cache` object. Declare each namespace in the
extension's `cache:` block.

| Method | Effect |
|---|---|
| `ctx.cache_get(namespace, key)` | Returns the stored string, or `()` if there is none. Test with `== ()` |
| `ctx.cache_put(namespace, key, value, ttl_seconds)` | Stores a string, for no longer than the namespace's `ttl` |
| `ctx.cache_delete(namespace, key)` | Removes an entry |

`ctx.capture_page_payload(page_url, script, timeout_ms[, auto_scroll])` loads a page in the solver's
browser with a named `browser_scripts` entry and returns the string it passes to `passPayload`.

For encoded or encrypted payloads, the `bytes_*` functions convert between strings, base64url, and
bytes without hitting the array limit. See "Byte primitives in hook scripts" in section 3.10 of
[`SPECIFICATION.md`](https://github.com/kani-app/kani/blob/main/SPECIFICATION.md).

## Required return actions

Every hook returns one action:

| Action | Effect |
|---|---|
| `proceed()` | Continue with the current request or response |
| `retry()` | Send the request again |
| `retry_after(seconds)` | Retry after a bounded delay |
| `fail(kind, reason)` | Stop with an error. `kind` is a short label of your choice; the message shows both |
| `refresh_auth(endpoint_id)` | Run the named endpoint to renew authentication, then retry |

Hook retries count against `metadata.rate_limit.max_hook_requests`. The smart HTTP client already
retries selected rate-limit and gateway failures before `on_status` runs. Do not use a `5xx` hook
to create an unbounded second retry policy.

Without a hook, any status outside `2xx` fails the request. The exception is a `404` on a later page of a
list, which ends the list. If a site answers `404` for "no results", accept it on that endpoint:

```yaml
endpoints:
  search:
    on_status:
      "404": proceed()
```

## Sandbox limits

The default operation, string, and array ceilings are controlled by `KANI_RHAI_MAX_OPS`,
`KANI_RHAI_MAX_STRING`, and `KANI_RHAI_MAX_ARRAY`. Expression depth and call levels are also
bounded. `eval` and module import/export are disabled. Anonymous functions work, for example
`list.sort(|a, b| a - b)`, and so does `try`/`catch`.

The string limit also applies to `resp.body`: reading a response longer than `KANI_RHAI_MAX_STRING`
(1 MB by default) fails the hook.

These limits apply to untrusted extension logic. If a script exceeds one, simplify the script
before raising a server-wide ceiling.

## Validate and test

`kani-cli validate` checks the syntax of every pure function and hook, and the status selectors.
`kani-cli check` also compiles the hooks as the server does at install, and reports calls to functions
that do not exist. Use REPL record/replay for repeatable
upstream fixtures instead of testing only against a live changing site.

```bash
cargo run -p kani-cli -- validate my-source.yaml
cargo run -p kani-cli -- check my-source.yaml
cargo run -p kani-cli -- repl inspect my-source.yaml
```
