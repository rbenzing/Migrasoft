# ADR-0012: Accept the curve library's advisory until `spake2` moves on

| | |
|---|---|
| Status | Accepted |
| Date | 2026-12-14 |
| Decided by | Engineering |

## Context

The code exchange in a direct transfer uses the `spake2` crate, version 0.4.0, whose curve library (`curve25519-dalek` 4.1.3) has an advisory: RUSTSEC-2026-0620, a bug in its AVX-512 backend.

That version can select the AVX-512 backend only on a nightly compiler. Releases are built on stable.

## Decision

Keep `spake2` 0.4.0 and record the exception.

- `deny.toml` ignores RUSTSEC-2026-0620, with the reason beside it.
- `.cargo/config.toml` forces the portable backend on any compiler, as the advisory recommends.

The alternative was a pre-release of `spake2` on the fixed curve library. A pre-release is a worse trade on a security path.

## Consequences

- CI's dependency check passes with one named exception instead of failing or being switched off.
- **Revisit** when `spake2` has a stable release on `curve25519-dalek` 5.1 or later. Then remove the entry from `deny.toml` and the setting from `.cargo/config.toml`, and supersede this record.
