# VSS folder backup

Migrasoft 0.10.70 adds point-in-time folder backup to the standard Windows desktop. Open **Backup**, enter an existing encrypted repository, the repository secret and an absolute source folder, then choose **Preview VSS backup**. Review both locations, enter the secret again, approve the exact plan and start the backup. Approve Windows UAC and confirm the source volume in the elevated dialog. On success, the resulting generation is available through the ordinary verify, restore and export workflows.

The source must be a folder below the root of a fixed local NTFS drive. The repository must be on a separate local NTFS volume with a different identity. The desktop reads only files accessible to its original Windows account. Unsupported entries, permission failures, writer problems and lost connections fail the operation without retrying against live files.

## Capture and cleanup

- The preview binds the source and destination identities to the authenticated repository header and publication directories. The caller rechecks the approval and retains the repository writer lock through publication.
- The same desktop image runs a typed elevated worker. The worker verifies the requesting process and volume, obtains explicit volume consent, coordinates a single-volume VSS copy snapshot and checks writer status before and after capture. The pipe carries a bounded shadow-device identifier and outcome, while file content and repository secrets stay with the normal desktop process.
- The desktop verifies the resolved shadow directory against the approved relative path and NTFS identity, captures the folder and verifies its encrypted objects. The worker releases writer state and deletes its owned snapshot set. The desktop commits the generation only after the worker confirms cleanup. On failure, unreferenced encrypted objects can be reclaimed through the repository's orphan cleanup workflow.

This is filesystem point-in-time capture for a single selected folder. Coordinated multi-volume capture and backup of selected VSS writer components are still open. Snapshot-fenced journal acceleration remains in the incremental-backup work.

## Native validation

In a disposable Windows 11 x64 VM, create an encrypted repository on a second NTFS volume. Back up and restore a fixture with a file open for shared reading and writing, then compare the restored contents with the point-in-time fixture. Repeat with UAC denied, volume consent declined, a protected descendant and the caller exiting after snapshot creation. Compare independent before-and-after shadow inventories and confirm the failed operations publish no generation. Test the exact standard desktop build. Linux browser mocks and cross-compilation cannot establish the Windows provider, writer, access or cleanup behavior.
