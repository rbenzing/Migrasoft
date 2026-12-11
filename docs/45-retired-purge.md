# 0.10.14 — retired-generation export and purge

Requirements: BAK-013, BAK-014, RES-016 (partial). All native execution remains unverified.

## Operation contract

- `export_retired` obtains a shared repository lock, authenticates commit sets, requires the chosen retired ID, verifies the generation, and writes an MA02 archive to a new file outside the repository. Visibility stays retired. Import the archive into a separate new repository to verify the recovery copy.
- `preview_retired_purge` requires at least one active generation and an existing retired target. It validates both commit directories (including pending/foreign entries), authenticates all active and retired manifests and verifies their referenced file contents, computes target-only chunk references, and generates a keyed BLAKE3 approval bound to the canonical repository path, repository ID, target ID, commit state and newly unreachable object bytes. The preview estimates newly unreachable stored bytes, not immediately reclaimed bytes.
- `purge_retired` requires the exact full typed ID and the preview approval, reacquires an exclusive OS lock, and recomputes the plan. Only the selected retired manifest is removed. No data objects or active manifests are deleted. A fresh orphan cleanup preview and its separate approval are necessary to remove unreferenced objects.
- If deletion succeeded but directory synchronization failed, inspect actual state and never blindly retry. Existing `sync_dir` performs directory sync on Unix only. Windows, SMB, abrupt power loss and hostile concurrent modification remain unverified or unsupported. Logical deletion is not secure erasure. Missing-manifest investigations must be resolved before purge or cleanup. Use trusted quiescent local repositories with all older versions closed. Maintain independently verified copies.

## Acceptance

Native tests: `cargo test -p migrasoft-core retired_ -- --nocapture` on Linux and Windows, plus full repository suite. Verify independent archive import after purge, shared and retired references, pending manifests, stale approval, reader/writer contention, and non-overwriting export. Manual Windows tests: interrupt before and after manifest removal, reopen and verify survivors, verify copied archive, run a separately approved orphan cleanup, inspect disk and test supported local filesystems. All mandatory hardware and durability gates remain open. Five independent Python reference tests exercise policy and local filesystem semantics, not Rust code.
