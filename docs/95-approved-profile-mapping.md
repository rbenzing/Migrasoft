# Approved Windows profile mappings

Migrasoft 0.10.65 completes the source implementation for explicit mapping of authenticated personal backups to initialized Windows profiles. The destination list shows accessible ProfileList registrations whose local directories can be verified by handle. Ambiguous registrations, backup registrations, inaccessible paths and unsupported path types are excluded.

In **Restore / verify**, choose a personal backup, find destination profiles, select one by SID and path, and preview the mapping. Approve the exact pair to save it as an encrypted, authenticated repository generation. Repeating the same save returns the existing record. Sign in as the intended destination, reopen the repository and source backup, then find the saved mapping for the personal merge. Merge still requires its own preview and approval.

The saved record binds the source generation and manifest to the destination SID, registered directory path, volume identity and directory file ID. The merge rechecks the data under its repository reader lease and verifies the signed-in Windows profile on both preview and execution. A changed backup, a replaced directory or a different signed-in account invalidates the mapping. An approved mapping can be retired through repository retention.

New-account provisioning, general cross-profile application, general ACL restoration and broad live merge remain in their feature groups. Native Windows 11 acceptance should exercise two initialized profiles with the same display name or changed directory identity, along with a valid approved mapping and an incorrect signed-in destination.
