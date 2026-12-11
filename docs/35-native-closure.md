# 0.10.4 native feasibility and SQLite recovery

Pre-alpha source only. No native gate is verified. Preserve all prior scope and GA blockers.

## NTFS journal

Microsoft Win32 contracts: [FSCTL_QUERY_USN_JOURNAL](https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ni-winioctl-fsctl_query_usn_journal), [USN_JOURNAL_DATA_V0](https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-usn_journal_data_v0), [READ_USN_JOURNAL_DATA_V0](https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-read_usn_journal_data_v0), [USN_RECORD_V2](https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-usn_record_v2).

`migrasoft-winfs::usn` validates both lower bounds, journal ID before and after the read, signed USN range, exact returned buffer size, record bounds/version, UTF-16 and monotonic cursors. A local volume handle is opened read-only. No journal configuration, mutation, or record-path traversal. Only V2 records are supported; any unsupported record causes an error. The example emits count only; source records are not printed. The UI is not elevated and does not invoke this probe.

On an isolated Windows NTFS test VM, from the root, use `cargo run -p migrasoft-winfs --example usn_probe -- C` with lab authorization. Confirm query/read on an existing journal; access denied or journal absent must be reported, never trigger automatic elevation or creation. Exercise journal rotation/reset on a separate disposable test volume under operator control, malformed record fixtures, and no-data pages. This is not an incremental scanner: no authenticated prior cursor/index, complete rename graph, volume identity binding, or VSS fence exists. All backups continue full scans.

## Protected DACL synthetic test

See [SetSecurityInfo](https://learn.microsoft.com/en-us/windows/win32/api/aclapi/nf-aclapi-setsecurityinfo). The Windows-only test creates a new empty file within a temporary directory and constructs a fixed protected DACL granting the current token user and SYSTEM full control. It does not accept an archived ACL or a path from the user. The test applies only DACL/protection flags on an owned handle with WRITE_DAC, then checks exact ACL bytes and protection via readback. Run `cargo test -p migrasoft-winfs protected_dacl_on_fresh_synthetic_file` on a disposable Windows lab. Test authored, not executed. This does not prove general translated descriptor applicability, inheritance, effective access, rollback, or ownership transfer. No new ACL write callable in production.

## SQLite recovery

Desktop Restore mode exposes a separate standalone database recovery. Use a trusted snapshot staged from the encrypted developer bundle; supply the SHA-256 recorded by the original export. New local directory only. The implementation refuses sidecars, validates path components and metadata, holds a deny-write/delete source handle on Windows, checks available space, streams and hashes exact bytes into a create-new staging file, verifies standalone SQLite DELETE mode and quick_check read-only, checks digest again, and publishes without replacement using a hard link within the new directory. Final digest readback is mandatory. If any operation fails, pending plaintext can remain; after publication a cleanup failure may also leave both names. Inspect rather than retry blindly. No arbitrary SQL, existing database replacement, schema migration or live service changes. Parent directories must be trusted and quiescent, not shared with hostile local processes. Filesystems without hard links fail closed. Full native Windows validation and direct encrypted snapshot recovery are outstanding. Do not use on production databases.

Acceptance: test valid export/recovery, row data readback, wrong hash no publication, duplicate destination, source sidecars, corrupted snapshot, capacity failure and Windows sharing conflicts. Validate real intended application separately.

## GA blockers

VSS-backed capture, production DACL application, broad profile reconstruction, automated vendor adapters and snapshot-fenced incremental acceleration remain incomplete. Native build and tests, accessibility, visual, mutation, hardware, security review, signing and release certification remain unverified. No 1.0 alpha feature-freeze claim.
