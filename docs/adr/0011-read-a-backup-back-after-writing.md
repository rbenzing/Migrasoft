# ADR-0011: Read a backup back from the drive after writing it

| | |
|---|---|
| Status | Accepted |
| Date | 2026-12-14 |
| Decided by | Engineering |

## Context

USB sticks fail, and counterfeit ones report more room than they have and lose what is written past it. A backup that cannot be read is found out on the new PC, when the old one may already be gone.

## Decision

After a backup to a drive is written, it is read back from the drive from its first byte to its last. Every block is checked against its seal and every file against its digest, and the totals against what was written. The person can skip the check; the result then says it was not checked.

Before writing, the app counts what the backup will hold with the same rules the backup uses, and refuses one that will not fit, with both numbers.

## Consequences

- A drive that does not give back what was written is found on the old PC, and the backup is removed with the reason.
- A backup takes about twice as long. Reading back is usually faster than writing.
- The count gives the progress screen a real percentage, and is recorded in the backup so that a restore shows one too.
- The count is an estimate: the backup is compressed and may need less, and files can change in between.
- The check reads through the operating system, which may answer from memory what it has just written. It proves the backup is well formed and, on most drives, that it reached the drive.
