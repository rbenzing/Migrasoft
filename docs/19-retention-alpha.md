# Reversible retention — alpha.11

Scope: BAK-008/010/013/014/020 partial. Retention is manual and reversible. It does **not** reclaim storage and is not a certified safe-deletion mechanism.

## Repository layout

`retired/` is lazily created in the same repository, alongside `commits/` and `objects/`. Retirement moves a single authenticated manifest by same-repository rename from `commits/<id>` to `retired/<id>`, without changing its encrypted bytes or removing any content object. Reactivation reverses that move. Normal list/restore/export uses active manifests; reactivate first. Existing MR01 object and MA02 archive formats are unchanged. Older versions ignore retired manifests; do not downgrade, manually garbage collect, or move manifests by hand.

The preview uses the authenticated active/retired manifest sets and a keyed BLAKE3 digest of repository identity, policy, set membership and exact commit bytes. Explicit selection and consent are required for each action. The backend recalculates the preview under the exclusive writer marker, rejects changes, requires a valid generation identifier, enforces 1–10,000 protected active generations and verifies the selected generation's entire file content before the move. Newest ordering follows recorded Unix seconds then generation ID descending (same-second order is arbitrary, not actual creation order). All backup types share the count policy, so review the precise ID and generation contents. No scheduled or bulk action. Limits are 10,000 active and 10,000 retired generations.

## Audit and potential GC

Audit authenticates all active and retired commits and verifies their files. It computes the union of referenced chunks across both sets. It reports syntactically valid unreferenced object names and total file lengths as a **potential** reclaim estimate, not verified disposable objects. Pending and unexpected entries remain untouched. No deletion API exists. Duplicate active/retired commit IDs or malformed retired entries stop maintenance. No recovery of stale locks or corrupt data is automatic.

## Safety and test limits

Use a trusted, inactive, local test repository. The current writer marker does not coordinate all readers across processes or machines; no other reader or writer may be accessing the repository. Existing checks are not race-proof against external filesystem mutation. A successful rename followed by a flush/readback error may leave the action applied; refresh and audit, do not retry blindly. Unix directory sync is attempted; Windows directory durability, removable filesystem and SMB rename/locking/power-loss behavior are unverified. Retired manifests are not separate backup copies. Keep independent verified backups. A future permanent GC needs a compatible reader/writer lock protocol, authenticated retention transaction, crash recovery, object validation and physical fault injection.

Native Rust tests and mock browser workflow are authored but not run locally. Python reference tests exercise the policy model and local rename semantics, not Rust implementation. Refer to `qa/alpha11-validation.txt` and the phase tracker.
