# ADR-0003: Encrypt with a password that is optional and on by default

| | |
|---|---|
| Status | Accepted |
| Date | 2026-12-14 |
| Decided by | The owner (the default); engineering (the construction) |

## Context

A backup holds a person's files and sits on a USB stick that can be lost. But a forgotten password makes the backup worthless, and some people move a PC across a desk and want no password.

## Decision

A password is optional and on by default, with at least eight characters.

- **With a password,** the key comes from Argon2id (64 MiB, three passes) and the backup is encrypted.
- **Without one,** a random key is stored in the header. The backup is still checked for damage, but anyone who has it can read it, and the interface says so.

Blocks are sealed with AES-256-GCM in the STREAM construction: one key per backup, and a nonce made of the block number and a last-block flag. The key is bound to the header, so a header from one backup does not open another.

## Consequences

- Blocks cannot be reordered, dropped, repeated or cut off at the end unnoticed, with or without a password.
- A wrong password is told apart from a damaged backup.
- There is no way to recover a backup whose password is lost, and the interface says that too.
- A known-answer test pins the key for a known password and salt. If it changes, existing backups stop opening.
