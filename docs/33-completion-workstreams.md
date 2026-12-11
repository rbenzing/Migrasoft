# 0.10.2 — Feature-completion workstreams

**Pre-alpha source only; use disposable test VMs and synthetic data.** This increment addresses parts of four previously incomplete requirements. All existing GA criteria and the original scope remain unchanged.

## Interactive MSI (APP-008/010/011/016/019)

The local user enters a staged ordinary MSI path, independent expected lowercase SHA-256 and exact ProductCode, ProductVersion, ProductName and Manufacturer. The directory must be new/trusted and contain only the selected MSI; normal-user process only. On fresh explicit consent the backend validates path, size, single link, hash and native MSI metadata. It rejects missing/external Cabinet declarations, rechecks the cached Windows trust policy and rejects a product already visible to Windows Installer (unknown state only). The fixed system-directory `msiexec.exe` is invoked with `/i <path> /norestart` and its native UI; no arbitrary arguments, shell, silent mode, or remote commands. Retained read handles deny write/delete of the package; parent directories must be trusted and quiescent. Exit 0, 3010 and 1641 are distinguished from cancellation/failure. Exact product registration/version is checked afterward. Registration is not functional application validation; reboot-required cases need follow-up. No automatic rollback, retry, or uninstall. An installer may run custom actions, request UAC, need external dependencies, or use internet access. Cached signature trust and the package's Manufacturer property are not proof of publisher provenance; independently vet the hash and vendor. Cabinet declarations are not a guarantee all payload dependencies are embedded. No cross-user registration or all-upgrade-product conflict guarantee. Do not execute unknown packages.

Manual acceptance: in a disposable Windows Home/Pro VM, use an independently obtained signed fixture with embedded cabinets, recorded source identity and known hash. Confirm wrong hash, wrong identity, unsigned/refused package, external media, existing product, elevated caller, stale input, cancelled consent and occupied folder fail before launch. Test interactive UAC, successful exact-version registration, user cancellation and restart-required outcomes. Verify target application actually launches/functions; inspect side effects, Windows event logs and installation state. Do not automatically uninstall, retry or restart. Test source file replacement and directory-race rejection; complete handle-relative containment remains open.

## SQLite online snapshot (developer consistency)

New `rusqlite` dependency with bundled SQLite and `backup` feature. Only trusted ordinary local SQLite input; sidecar path preflight and read-only connection with trusted_schema disabled. Snapshot into a new directory (`snapshot.sqlite3`); incremental native backup page steps and bounded busy retry/time budget, logical 16 GiB limit, standalone DELETE journal-mode finalization and quick_check before/after reopen. Sync and SHA-256 report. The source may be active and SQLite may access/create WAL/SHM sidecars. No custom VFS/SQLCipher, network storage, arbitrary user SQL or general database migration. Output is plaintext until the user selects it in existing encrypted developer export workflow. Failed output retained for manual review; never use it as only copy. The 30-minute bound applies to the backup-step loop, not all OS calls or quick_check. Logical page limits are not disk reservation. No untrusted database parsing claim.

Acceptance: use a source with committed WAL rows and disabled autocheckpoint; export while it is open, compare rows and confirm later commits do not affect snapshot; verify no destination sidecars, check hash, encrypt via developer exports and restore to a new directory. Include busy locks, changed paths, corrupt/unsupported databases, existing destination, full disk, long paths, and crash interruption. Test exact native dependency build, SBOM and vulnerability scan. The independent Python sqlite3 fixture is not evidence of rusqlite execution.

## Current Windows profile identity (USR-007/012)

Query process TokenUser and GetUserProfileDirectoryW using one token; parse bounded SID and match the unique ProfileList SID. Require ordinary local paths, reject unsafe metadata and compare opened directory volume serial/file index. Candidate eligibility requires canonical supported account SID, matching directory identity and non-elevated process. Report the native and registry paths and mismatch. No account creation, authentication-token transfer, other-account mapping or ACL application. A matching token/root is only evidence for the current process; it is not authorization to apply archived permissions.

Acceptance: local and Microsoft account fixtures, elevated and standard launch, moved local profiles, missing/mismatched registration, malformed registry, reparse path and temporary profile. Compare with `whoami /user` and actual profile directory; verify no mutations. Confirm future SID mapping must still be explicitly approved.

## Peer route preflight (NET-014/016/017, BAK-019)

Windows IP Helper GetIpAddrTable provides IPv4 addresses, masks and volatile interface indexes; GetBestInterface identifies the current best route. Reject ambiguous/unassigned source addresses or mismatch at setup and connection boundaries; sender socket still binds to the explicitly selected source IP. Check receiver local address, expected sender, capacity before staging, and deny source write/delete sharing on Windows while sending. No route/firewall changes. This is a preflight observation, not IP_UNICAST_IF pinning, continuous monitoring or physical-link proof. Native route changes during transfer and resume remain open. It may conservatively refuse legitimate multihomed routes. Linux tests do not exercise Windows route validation.

Acceptance: two Windows PCs with actual USB4 link-local IPs plus active Wi-Fi and Ethernet; verify IP helper values against Get-NetIPAddress and route selection, demonstrate refusal on mismatched route, trace real traffic/counters on intended USB4 adapter, disconnect mid-transfer and verify no unintended fallback or corrupted publication. Exercise private Ethernet/Wi-Fi, loopback, duplicate addresses, full disk and source contention. Test physical USB4/Thunderbolt and SMB separately.

## Sources for API contracts

- Microsoft Windows Installer command options: https://learn.microsoft.com/en-us/windows/win32/msi/standard-installer-command-line-options
- Windows Installer return codes: https://learn.microsoft.com/en-us/windows/win32/msi/error-codes
- MSI product state: https://learn.microsoft.com/en-us/windows/win32/api/msi/nf-msi-msiqueryproductstatew
- Rusqlite backup API: https://docs.rs/rusqlite/0.37.0/rusqlite/backup/index.html
- SQLite backup API: https://www.sqlite.org/backup.html
- Windows access tokens: https://learn.microsoft.com/en-us/windows/win32/secauthz/access-tokens
- GetUserProfileDirectoryW: https://learn.microsoft.com/en-us/windows/win32/api/userenv/nf-userenv-getuserprofiledirectoryw
- IPv4 interface table: https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getipaddrtable
- Best interface: https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getbestinterface
