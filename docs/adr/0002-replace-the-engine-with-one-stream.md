# ADR-0002: Replace the engine: a backup is one stream

| | |
|---|---|
| Status | Accepted |
| Date | 2026-12-14 |
| Decided by | Engineering |

## Context

The old engine refused a backup of more than 20,000 files or 32 folder levels, so it could not hold a real Windows profile. Incremental backup and permission capture were woven into its central path, so it could not be cut down to what [ADR-0001](0001-one-full-backup-in-a-wizard.md) asks for.

The new product also has to send a backup straight to another PC, which should not be a second implementation.

## Decision

The engine was replaced, not pruned. A backup is a single stream, written once and read back in order, in three layers:

- **Blocks:** up to 1 MiB each, compressed with Zstandard when that helps, sealed with AES-256-GCM.
- **Records:** one Begin, then documents, directories and files, then one End.
- **Trees:** walking folders into records, and restoring records into folders.

On a drive the stream is split into part files of 2 GiB. Over a connection it is one part. The old engine, its 100-odd commands and about 440 files were deleted.

## Consequences

- No limit on the number of files or the size of one.
- The same code writes to a drive and to another PC.
- FAT32 drives work, because no part reaches 4 GiB.
- There is no index. A backup cannot be browsed or have one file taken out without reading up to it; a restore reads the whole stream. That fits one full restore and nothing else.
- A file's size is only known after it has been read, so it is written after the data.
- Backups made by 0.10.x and earlier cannot be opened.
- The layout is in the [data model](../data-model.md).
