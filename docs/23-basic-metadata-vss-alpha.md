# Basic Windows attributes and VSS lab — alpha.15

Requirements: FS-003 (partial), FS-017 (lab only), RES-016, BAK-015.

## Metadata contract
`times.attributes` is optional, with integer bitmask 0x2027 (read-only 0x1, hidden 0x2, system 0x4, archive 0x20, not-content-indexed 0x2000). Reject all other bits in this field, including NORMAL and DIRECTORY (derived, not stored). New Windows ordinary-file and directory manifests store the mask. Old timestamp-only entries omit it and do not assert any destination attributes. JSON serialization for old metadata remains unchanged, preserving approved journal hashes. Older alpha versions reject the new field. No repository downgrade or mixed-version access. Non-Windows restores of Windows metadata remain unsupported.

Apply the supported flags and creation/last-write time with FileBasicInfo, on a handle opened with FILE_WRITE_ATTRIBUTES and no write/delete sharing. A zero mask is encoded as FILE_ATTRIBUTE_NORMAL because zero passed to FileBasicInfo leaves attributes unchanged. Reject nonordinary destination attributes, links and streams. Read back exact mask and times; failure leaves an incomplete restore. Finish in reverse parent-first order. Completed journal resume is verification-only. Incomplete resume may reapply approved flags, just as for timestamps. Read-only files may require manual attribute clearing for disposable test cleanup. Root folder metadata in ordinary single-root backups, access time, change time, compression/sparse semantics, ACLs, SIDs, ADS and links are not preserved by this feature. Path and ancestor checks are not race-proof; trusted dedicated local NTFS trees only.

## VSS synthetic point-in-time lab
The separate Windows SDK requester (not desktop code) creates a unique root fixture with CREATE_NEW, writes and flushes baseline bytes, then creates a transient writer-aware snapshot. It changes the same open live file handle, closes it, checks the live bytes and reads the original bytes through the snapshot device object. It aborts the test, deletes only its own snapshot set, and removes its synthetic fixture. A crash may leave the synthetic file and temporary snapshot; compare inventory and restore VM checkpoint if needed. Never execute outside a disposable elevated Windows lab. No repository write, persistent exposure, application-consistency claim or successful-backup notification. Follow `docs/15-privilege-vss-lab-alpha.md` for native lab invocation. CI builds the lab, but does not execute it.

References:
- https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-file_basic_info
- https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-setfileinformationbyhandle
- https://learn.microsoft.com/en-us/windows/win32/api/vss/ns-vss-vss_snapshot_prop

## Evidence
Native Windows full/selected/archive roundtrip and completed-recovery mutation rejection test authored; mask and legacy serde tests authored. No native build, VSS run, visual or mutation evidence in this environment. See QA report.
