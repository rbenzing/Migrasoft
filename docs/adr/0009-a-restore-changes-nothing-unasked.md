# ADR-0009: A restore changes nothing the person did not choose

| | |
|---|---|
| Status | Accepted |
| Date | 2026-12-14 |
| Decided by | The owner (the defaults); engineering (the mechanism) |

## Context

A restore writes into a PC that already has files, often with the same names: the new PC's own Documents folder, a freshly installed application's settings. A backup may also be damaged, or made by someone else.

## Decision

- **Files already on the new PC are kept** unless the person chooses to replace them.
- **Application data is the exception:** by default it replaces what a freshly installed application made for itself. The restore screen can turn that off.
- **Each file is written under a temporary name,** checked against its digest, flushed to the drive, and only then given its real name.
- **Each profile goes to the profile of the same name.** A second profile with no namesake starts left out. Two things are never given the same destination, and a profile is only restored into a profile.
- **A restore never writes through a link** and never leaves its destination folder.
- **A report is left on the desktop** as a text file, never over an earlier one.

## Consequences

- A power cut leaves a file whole or absent, never half written under its real name. Flushing costs about half a millisecond a file on the development PC.
- A second run of an interrupted restore skips what is already there.
- Two people's files cannot be mixed by accident.
- Hidden and system marks and folder dates are put back; file permissions are not carried.
- See [backup and restore](../design/backup-and-restore.md).
