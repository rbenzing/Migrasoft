# ADR-0001: One full backup, made and restored in a wizard

| | |
|---|---|
| Status | Accepted |
| Date | 2026-12-14 |
| Decided by | The owner |

## Context

The first versions grew into a backup system: a repository the user had to create, incremental backups, generations, retention, repair, and workflows for Git, Docker, WSL and Hyper-V. The owner reviewed the app and reset its scope. The word "repository" had only ever been a figure of speech, and scheduled or incremental backups were never wanted.

The person using it is moving from one Windows 11 PC to another, or doing that for someone else. They should not need to know how a backup is stored.

## Decision

Migrasoft makes one full backup and puts it on the new PC. The whole product is one path:

1. Choose the user profiles, and any other folders.
2. Choose the applications to preserve.
3. Choose the Windows settings.
4. Choose where it goes: a drive, or straight to another PC.
5. Start.

On the new PC: open the backup, choose what to put back, start. There is nothing to set up first. A feature that is not on this path is not in the product.

## Consequences

- There are no schedules, no incremental backups and no history. Every backup is whole and stands alone.
- The interface never says "repository", "generation" or "chunk".
- Anything else that is easy to carry may be added, but only inside this flow.
- Everything outside it was deleted, not hidden: see [ADR-0002](0002-replace-the-engine-with-one-stream.md).
- [PRODUCT.md](../../PRODUCT.md) is the definition of the product and wins over any document here.
