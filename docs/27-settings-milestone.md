# Windows settings milestone 0.6.0

## Contract and evidence

27 fixed HKCU numeric preference candidates are captured; 15 are eligible for experimental restoration only where the destination already contains a valid canonical value. Other candidates are read-only. No key creation, policy modification, account switching or elevation. A source schema v1 has exactly the original nine rules; v2 covers the current 27. Missing, invalid and unavailable observations are explicit. New entries are not inferred from legacy snapshots. Snapshot filenames bind the schema; repository format is otherwise unchanged. Older readers cannot interpret v2 settings snapshots.

The rule catalog is in `crates/migrasoft-core/src/settings.rs`; the backend determines writable eligibility. The write path rechecks existing registry types, exact canonical numeric representation, selected values, and known policy branches before writes. Canonical decimal strings can be recovered byte-for-byte; noncanonical destination strings are refused. The guard checks selected HKCU/HKLM policy branches conservatively, not every policy, MDM or effective restriction. Checkpoint and best-effort compensation are not transactional. No effective shell-state proof, native compile or cross-build validation. Use only disposable Windows test systems.

## Research references

- Microsoft Windows 11 settings reference: https://learn.microsoft.com/en-us/windows/apps/develop/settings/settings-windows-11 (Start, typing, touch keyboard, Game Mode candidates).
- Microsoft Group Policy Preferences folder options: https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-gppref/a6ca3a17-1971-4b22-bf3b-e1a5d5c50fca (Explorer candidate registry mappings; older specification, requires Windows 11 testing).
- Windows backup and restore catalog: https://learn.microsoft.com/en-us/windows/configuration/windows-backup/catalog (coverage input; not an assertion of consumer parity).

## Acceptance still open

Native compile and tests; verify each mapping and type on supported Home/Pro builds; test effective state after logoff/restart; policy/MDM detection and negative cases; durable recovery after process termination; scope/identity binding; comprehensive setting-level parity. Prior VSS, ACL and profile restore blockers are unchanged. New minor version is milestone entry, not feature completion.
