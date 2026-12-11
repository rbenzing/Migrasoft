# Privilege preflight and isolated VSS requester — alpha.7

Requirements: CORE-006, SEC-005, SEC-006 (not satisfied), FS-017 (prototype only), RES-018. Neither a privileged broker nor snapshot-backed backup is implemented by this increment.

## Token preflight
The ordinary desktop process queries its own token using TOKEN_QUERY only. The Windows-specific crate calls OpenProcessToken, GetTokenInformation and LookupPrivilegeValueW, with handle ownership and bounded TOKEN_PRIVILEGES parsing. It displays elevation type, session ID, and the presence/enabled bits for SeBackupPrivilege, SeRestorePrivilege, SeSecurityPrivilege and SeTakeOwnershipPrivilege. No AdjustTokenPrivileges, impersonation or UAC invocation occurs. Presence of a privilege, an elevated token, or the report itself must never authorize a privileged operation. An elevated desktop is discouraged. The UI exposes the diagnostic in Inventory. No token data is transmitted or archived by this feature.

Microsoft references:
- https://learn.microsoft.com/en-us/windows/win32/api/winnt/ne-winnt-token_information_class
- https://learn.microsoft.com/en-us/windows/win32/secauthz/privileges

## VSS proof of concept

Alpha.15 extends this historical lab with a synthetic point-in-time read. See `23-basic-metadata-vss-alpha.md` for the current behavior.
`labs/vss/requester.cpp` is a small Windows SDK interoperability experiment separate from the Rust application. Using the SDK headers avoids hand-written COM vtable layouts. The final portable executable must not depend on the lab executable. It uses an isolated process and initializes COM security, creates an auto-release VSS_CTX_BACKUP snapshot set, chooses non-component copy backup, gathers writer metadata, prepares, creates a snapshot, checks reported writer states, and queries its device object. It never copies files or calls BackupComplete. Because no backup is committed, it attempts AbortBackup and deletion of its own snapshot set, releases metadata and COM objects, and reports cleanup errors. Auto-release is a second cleanup mechanism, not proof that no snapshots remain. It does not expose the device path, modify existing snapshots, or attempt persistence. Wait requests are bounded but COM/provider calls may still block; cancellation is best effort. Writer status checks alone do not prove application consistency or completeness. No database writer components or dependency volumes are selected yet.

### Manual lab (NOT production)
Use a disposable Windows 11 x64 VM with a checkpoint and a fixed test volume. Ensure no valuable data or concurrent backups; VSS can pause writers and consume space. Use the x64 MSVC Developer PowerShell with Windows SDK and run `./labs/vss/build.ps1` to compile only. In an explicitly elevated lab shell, record existing VSS snapshot inventory (`vssadmin list shadows`), then run `./labs/vss/vss-lab.exe --disposable-lab D:\` (substitute the actual disposable local fixed volume). Record exit code and output; compare shadow inventory and writer status before/after. Exit 0 means the requester reached its planned cleanup path, not that a backup or full cleanup has been independently proven. Never remove unrelated snapshots. Restore the disposable VM checkpoint if cleanup or writer recovery fails. Test standard-user failure, invalid inputs, provider errors, low disk and aborted operations; no auto-run in CI.

Microsoft references:
- https://learn.microsoft.com/en-us/windows/win32/vss/simple-shadow-copy-creation-for-backup
- https://learn.microsoft.com/en-us/windows/win32/vss/determining-writer-status
- https://learn.microsoft.com/en-us/windows/win32/vss/aborting-vss-operations
- https://learn.microsoft.com/en-us/windows/win32/vss/overview-of-backup-termination

## Next steps / blockers
Compile the actual C++ and Rust code on Windows, execute only in a disposable VM, independently verify cleanup and writer recovery. Design a broker with authenticated local IPC, verified process and logon identity, UAC consent, least privilege, exact operation/path grants, no arbitrary commands, and crash cleanup. Then integrate a scoped VSS requester into that broker; map canonical selected volume paths to snapshot paths, preserve writer metadata and dependency sets, keep the snapshot alive until durable repository commit, signal backup completion only on actual success, and handle abort/recovery. Until then ordinary file scanning remains non-VSS and must not be advertised as application-consistent.
