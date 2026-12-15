# ADR-0008: Read files in use from a snapshot taken by a worker process

| | |
|---|---|
| Status | Accepted |
| Date | 2026-12-14 |
| Decided by | Engineering |

## Context

A file that another program holds open cannot be read where it is: a mail store, a browser profile, a running database. Skipping them loses exactly the data people care about.

Windows can take a snapshot of a drive (the Volume Shadow Copy Service) in which every file is readable as it was at that moment. It needs administrator rights, and process-wide COM security settings that cannot be applied once the app's window has started.

## Decision

When the app has administrator rights, a backup reads its folders from a snapshot. The snapshot is taken by a worker: the same program started with `--snapshot-worker`, with no window. The app sends folder paths over the worker's standard input; the worker answers with the same folders inside the snapshot, and holds the snapshot until the pipe closes.

Without administrator rights nothing changes: files in use are skipped and listed, and the destination step says how to include them.

## Consequences

- The snapshot is removed when the backup finishes, fails, or the app is closed, because the pipe closes in every case.
- Only folder paths cross between the two processes.
- A folder on a drive Windows cannot snapshot (a USB stick, a network drive, a drive that is not NTFS) is read where it lives, and the result names it.
- If no snapshot can be taken, the backup carries on from the live files and says why.
- A snapshot that Windows removed early fails the backup: what was read from it may not be whole.
- It adds one C++ file, the only one in the project. See [snapshots and administrator rights](../design/snapshots-and-elevation.md).
