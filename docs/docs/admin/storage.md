# Storage

## Data and library roots

| Location | Contents | Backup priority |
|---|---|---|
| Data directory | SQLite database, generated keys, installed extensions, caches, and browser profiles | Critical |
| Library directory | Covers, chapter payloads, CBZ archives, and manifests | High, but some source-backed content may be recoverable |

The Docker image uses `/data` and `/library`. Binary installations use `KANI_DATA_DIR` and the
library setting or `KANI_LIBRARY_DIR` override.

**Settings → Storage** shows disk usage and runs the library integrity check.

## Moving the library

Change the library path under **Settings → Advanced**. Paths are resolved on the server, not in the
administrator's browser. Check free space on the target first.

Saving a new path opens a window with three choices:

- **Move files** copies the library to the new folder, checks that every file arrived, switches to
  it, and then removes the old folder. The new folder must be empty or not exist yet, and neither
  folder may contain the other. Downloads wait until the move is finished. If the move fails, the
  old folder stays in use and Kani removes only what it had copied.
- **Change path only** switches to the new folder and moves nothing. Use it when you have already
  moved the files yourself.
- **Cancel** changes nothing.

When `KANI_LIBRARY_DIR` is set, as it is in the Docker image, the path cannot be changed in Kani. In
Docker, move the files yourself and change the folder that is mounted at `/library`.

## Checking the library

The integrity check on **Settings → Storage** compares the database with the files on disk. Its
repair stops without changing anything when the library folder cannot be read, or when none of the
stored chapters are in it, because that usually means a drive is not connected.

Files that belong to a series in the trash, and copies set aside when a chapter was replaced, are not
listed as orphaned and cannot be deleted from there.

## SQLite

Kani uses SQLite in WAL mode with separate read capacity and serialized writes. Keep `kani.db` on a
local filesystem with correct POSIX-style locking. Network filesystems frequently cause `database
is locked` errors or corruption risks.

Do not edit the database while Kani is running. Use application APIs, backup/restore, and supported
migrations.

## Disk pressure

The maintenance settings include a disk-warning threshold, trash retention, audit retention, and
thumbnail formats. Diagnostics shows current storage state. Treat a warning as a capacity event:
pause large downloads or exports, clear supported disposable data, and add capacity before the
filesystem reaches zero free bytes.

Deleting a manga moves it to trash. Purge through **Settings → Trash** so database and filesystem
state remain consistent. Chapter downloads can be deleted independently while preserving metadata
and progress.

## Object storage

Kani currently uses filesystem paths and does not provide a general S3-compatible library backend.
Mounting object storage through a filesystem adapter does not automatically make its consistency
and locking semantics safe for SQLite or library mutation.
