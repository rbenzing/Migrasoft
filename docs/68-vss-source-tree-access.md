# VSS approval source tree access

The non-elevated lab opens live source directories with list access and regular files with read access. It collects the relative path and native identity of each entry without reading file contents. The census is capped at 1,024 entries including the root and 16 child levels. Unsafe names, case collisions, reparse or unsupported entries, hard-linked files, streams and cross-volume results cause refusal.

The lab binds the initial census to pending consent. It checks the caller token and source root around every scan. On approval it requires a fresh census before taking the repository writer lock and another census with the lock held. A new, removed or replaced entry or denied access stops the operation. The ordinary desktop preflight still probes the selected root directories.

These are point-in-time live access observations, with directory handles retained while walking each branch. The census does not retain all child handles across approval, hash data, or authorize traversal of a shadow copy. Production capture still needs under-caller access enforcement on the actual immutable source and Windows execution evidence.

## Native acceptance

Use the disposable two-volume NTFS fixture from `docs/62-vss-repository-binding.md`. Run `cargo test -p migrasoft-core native_guarded_approval -- --ignored` as a standard user. The lab test adds a file after issuing approval and verifies refusal without a writer lock marker. For a native ACL case, set `MIGRASOFT_VSS_TEST_DENIED_DESCENDANT` to a listable source containing a regular file that denies the user content read. Run `cargo test -p migrasoft-core native_snapshot_source_rejects_denied_descendant -- --ignored`. Both native tests are pending.
