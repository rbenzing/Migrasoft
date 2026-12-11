# VSS source access preflight

The ordinary non-elevated preflight now requests `FILE_LIST_DIRECTORY` on the same source handle used for identity checks. It also checks that fresh opens of the requested and canonical paths have the same directory identity and volume under the same access requirements. This distinguishes directory-list access from metadata-only visibility and checks for lost list access while the old handle remains open. The destination continues to be inspected with metadata access.

The preflight records the original primary token and checks it before and after directory observation, including when the test-only guarded approval is consumed. Impersonation, elevation and enabled backup, restore, security or take-ownership privileges cause refusal. Production work must still establish descendant access, destination repository authorization and operation-specific consent. All these checks are read-only and scoped to candidate preflight.

## Native acceptance

In a disposable Windows x64 VM, use a standard user and two separate test NTFS volumes. Configure a dedicated source fixture to permit read attributes but deny list directory for that user. Set `MIGRASOFT_VSS_TEST_DENIED_LIST` to that directory and run `cargo test -p migrasoft-core native_snapshot_source_requires_list_access -- --ignored`. Use the two-volume fixture in `docs/57-guarded-snapshot-approval.md` for the positive case. In a separate run, revoke list access after the source guard is opened and verify reobservation refuses the old approval. Also verify clean refusal for remapped drive paths and impersonating threads. Native results are pending.

Windows API reference: [File security and access rights](https://learn.microsoft.com/windows/win32/fileio/file-security-and-access-rights).
