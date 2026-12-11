# Repository reconciliation in Migrasoft 0.10.60

The repository retention, garbage collection and matching-copy repair feature is complete in source. It implements the approved backup requirement for crash-safe commits and safe retention and garbage collection (BAK).

## Recover a generation

In **Restore / verify**, open the target repository and enter a separate matching repository as the donor. Choose **List donor generations** to inspect authenticated active and retired manifests, or enter the exact donor generation ID. Select **Active** or **Retired** for the target and preview the operation. Compare the two locations in the preview, re-enter the repository secret and approve the exact repair.

The repair binds approval to the source and destination, both manifest locations and the planned replacements. An authenticated target or the same generation in the opposite target location blocks replacement. Damaged files are preserved in quarantine. The service verifies all referenced content before publishing the repaired manifest. Repaired retired generations remain hidden from the active recovery list and can be exported or reactivated through retention.

## Reconcile an interrupted write

Preview interrupted writes before approving recovery. Single-link staged files go through verified quarantine. On Unix, a two-link staged file can be cleared only if the service authenticates its content and matches the other link to the exact canonical object or active/retired manifest. Recovery removes the redundant staging name and leaves the published file in place. Unknown entries and links without a proven publication remain in place.

Repair requires an authenticated repository header and a matching donor for damaged or missing backup content. Native Windows and SMB crash and durability checks are tracked separately.
