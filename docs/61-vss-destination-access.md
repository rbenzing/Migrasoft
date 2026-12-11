# VSS destination access preflight

The initial destination handle and fresh opens of both the requested and canonical paths now request `FILE_ADD_FILE`, `FILE_ADD_SUBDIRECTORY` and read attributes on the existing destination directory. They keep final reparse checks, identity checks, and the unchanged non-elevated primary token requirement. The preflight performs no child creation, overwrite or deletion. Reopening with those rights checks for a changed ACL even when the pinned handle still has the original access.

Destination opens permit write sharing so the pinned and fresh handles can hold the requested access concurrently. Delete sharing remains denied. Source sharing stays read-only. Concurrent destination writes are possible, and this check does not reserve space, authorize updates to an existing repository, or verify the rights of every descendant.

## Native acceptance

On a disposable Windows x64 VM with two separate NTFS volumes, set `MIGRASOFT_VSS_TEST_SOURCE` to a listable source and `MIGRASOFT_VSS_TEST_DESTINATION` to an empty writable test directory. Set `MIGRASOFT_VSS_TEST_DENIED_ADD_FILE` and `MIGRASOFT_VSS_TEST_DENIED_ADD_DIRECTORY` to separate destinations granting read attributes and denying the named operation. Run `cargo test -p migrasoft-core native_snapshot_destination -- --ignored`. The success case must leave the destination empty. Both deny cases must refuse preflight. Also exercise a rights change between initial observation and approval consumption, and verify that the fresh destination open fails. Native execution is pending.

Windows API reference: [File access rights constants](https://learn.microsoft.com/windows/win32/fileio/file-access-rights-constants).
