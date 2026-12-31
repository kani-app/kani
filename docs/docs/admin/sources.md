# Sources

A source is an extension that teaches Kani how to browse, search, refresh, and download from an
external service. Sources run as WASM components or through the declarative YAML backend and can
use only host capabilities exposed by Kani.

## Install methods

Depending on permissions and operator policy, Kani can install:

- A signed extension from a configured repository.
- A YAML extension file or HTTPS URL.
- A WASM component upload or HTTPS URL.

Repository installation is preferred for third-party distribution because it verifies the
repository index, artifact digest, and author signature and provides an update relationship.
Direct installation is intended for development or an operator who already controls the artifact.

`KANI_SOURCE_INSTALL_ALLOWED=false` blocks every new installation path while leaving existing
sources and operator reload workflows available.

## Review capabilities

Before installation, review the extension's identity, version, minimum Kani version, required host
capabilities, declared hosts, scripting or browser requirement, and `unrestricted_http` flag.
WASM prevents arbitrary filesystem access, but granted host functions still perform real network,
cache, parsing, and scripting work on the extension's behalf.

An extension with `unrestricted_http` can request hosts beyond its base URL. A browser-based source
sends its capture script to the configured solver, which runs it in a browser holding a profile
kept for that source.

Such an extension is installed but does not run until someone who may install sources allows
unrestricted access. Kani asks at install, and again when an update first requests it, which stops
the source until you answer. If you decline, allow it later under **Status** on the source's
Settings tab. Approval is kept across updates and restarts, and deleting the source withdraws it.

## Change of author

Kani remembers which repository a source came from and which author signed it. Replacing it with an
extension signed by someone else, or with an unsigned file, needs your confirmation, because the
replacement takes over the source's preferences and network access. Continue only if you expected
the change, for example because a maintainer announced a new key.

## Configure a source

Open the source details page to enable or disable it, mark it as a favourite, configure declared
preferences, inspect filters and capabilities, and browse its content. Preferences are defined by
the extension and can include booleans, selections, numbers, text, and multi-value lists.

**Status** on the Settings tab says whether a source can be used:

| Status | Meaning |
|---|---|
| On | Loaded and ready to use |
| Off | Switched off. Updating or reloading it does not switch it on |
| Needs approval | Waiting for someone to allow unrestricted access |
| Failed | Its file could not be loaded; the reason is shown. Kani tries again at every start |

Disabling a source preserves local library data and downloads but prevents remote calls. Re-enable
it before refresh, migration, or remote-only reading.

Deleting a source removes its extension file, preferences, health history, cached data, and any
local network access granted to it. Its series and downloads stay in the library, marked as
orphaned, until you install the source again or migrate them. A deleted source comes back only
when it is installed again: Kani ignores a file for it found in the extension directory at startup.

## Health and recovery

**Settings → Sources health** shows load state, recent failures, circuit breakers, browser support,
and relevant limits. Reload asks Kani to replace the in-memory backend from the on-disk artifact.
Use it after an operator has deliberately replaced a local development artifact. Reloading a source, or
installing a new version of it, also lifts a block caused by repeated failures.

When a source stops working:

1. Check whether its upstream site is reachable and changed.
2. Open the source's page: it says why the last listing failed. Source health shows what failed last, why,
   and at which address. "Nothing on it matched" means the site answered, but its layout has changed.
3. Refresh its trusted repository and review any update.
4. Test search, manga details, chapters, and pages after updating.
5. Preserve the previous artifact until the new version is proven.

## Updates and compatibility

Kani checks its repositories once a day. A source with a newer version is marked **Update** in the
source list, and its Settings tab shows the version and an **Update** button. Nothing is installed
until you choose it. Turn the check off with **Check for updates** in the Advanced settings.

Kani validates the digest, signature, minimum host version, and required capabilities before
installation. A failed update must not replace the working database row and artifact.

Source updates are independent from server upgrades. Review both sets of release notes when an
extension begins requiring a newer host capability.

See [Extension repositories](extension-repositories.md) and
[Extension authoring](../extension-authoring/yaml-schema.md).

## Self-hosted sources on your network

Kani refuses to let a source reach private, loopback or cloud-metadata addresses, so a public
extension cannot use it to probe your LAN. For a source that should talk to your own server,
such as a Komga instance, an administrator can grant it specific hosts: open the source's
settings and list them under **Local network hosts**, one per line as `host` or `host:port`
(for example `komga.lan:25600` or `192.168.1.20:25600`).

The grant applies to that source alone, including its cover and page images and downloads, and
LAN names resolve through the server's own DNS and `/etc/hosts`. Loopback (`localhost`,
`127.0.0.1`) and link-local addresses cannot be granted; if the server runs on the same machine,
use the machine's LAN address and make sure the server listens on it.
