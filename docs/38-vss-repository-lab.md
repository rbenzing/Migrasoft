# Snapshot-to-repository acceptance bridge (0.10.7)

**Status:** isolated, opt-in lab source. Native compilation and execution are outstanding. No production VSS capture, elevated file access, arbitrary shadow-path backup or desktop operation is enabled. No new release gate is verified.

## Design and scope

Microsoft documents obtaining the shadow device path through `IVssBackupComponents::GetSnapshotProperties` and appending a volume-relative path to access point-in-time data. Reparse/mount points require independent volume handling; writer metadata and completion must be managed separately from simple file reads.

References: [Requester Access to Shadow Copied Data](https://learn.microsoft.com/en-us/windows/win32/vss/requestor-access-to-shadow-copied-data), [Overview of Actual Backup Of Files](https://learn.microsoft.com/en-us/windows/win32/vss/overview-of-actual-backup-of-files), [Working with Mounted Folders and Reparse Points](https://learn.microsoft.com/en-us/windows/win32/vss/working-with-reparse-and-mount-points), [Aborting VSS Operations](https://learn.microsoft.com/en-us/windows/win32/vss/aborting-vss-operations). Reviewed 2026-12-08.

The existing SDK requester now creates a randomly named synthetic two-file tree on a selected fixed drive. It flushes the fixture and leaves its main file open while coordinating VSS writers and creating a transient copy snapshot. It checks snapshot/set identity, original volume and created state. After creation it changes the main live file and creates a new live-only file. The snapshot must contain the original main and nested contents and omit the live-only file. The `--repository-lab` mode invokes a fixed, absolute sibling Rust lab executable while the requester is alive; child failure or timeout prevents an acceptance pass. The original standalone lab mode remains available.

The Rust feature `vss-lab` is opt-in. The current requester checks the exact synthetic tree and sends only verified bytes to its fixed child. See `docs/71-vss-fixture-pipe.md` for the current process contract. The child verifies, exports, imports and restores the synthetic generation and compares contents. The known lab password protects no real data.

The requester aborts rather than sending a successful writer backup notification: no writer component backup is claimed. It deletes only its own snapshot set, attempts a property lookup to confirm removal, and removes only the explicitly created fixture paths. The parent and child report nonzero exit for failed checks. Provider/RPC calls, cleanup after process termination, the device-path parser's compatibility, actual writer state, effective filesystem behavior and crash durability are unverified. An abrupt termination can leave synthetic fixtures, snapshots, or temporary data; inspect and revert the disposable VM. The temporary lab repository is not retained on success.

## Manual Windows acceptance (P03 / FS-017 / BAK-001 / RES-016, partial)

1. Use an isolated Windows 11 x64 VM, fixed NTFS test drive, VSS available, no important data. Record pre-run snapshot inventory and writer status (`vssadmin list shadows`, `vssadmin list writers`) from the lab. Take a VM checkpoint. Do not run an elevated executable from a user-writable or untrusted build directory.
2. In a normal x64 MSVC developer shell with Rust MSVC target installed, run `powershell -NoProfile -File labs/vss/build-repository-lab.ps1`. Both binaries must compile. Copy `vss-lab.exe` and `vss_repository_lab.exe` to a trusted administrator-only directory. Inspect binaries and source before elevation. CI performs build only.
3. In an elevated lab shell in that directory, execute `vss-lab.exe --repository-lab C:\` (substitute the disposable fixed drive). Record stdout/stderr and exit code. The expected result is a successful writer-status check, Rust repository round trip, successful cleanup, and exit 0. On failure do not relabel as pass; capture the stage, HRESULT or Rust error.
4. Reinspect snapshot inventory, writer status and fixture directories; compare with the initial evidence. A missing or failed check is not a passing result. Repeat on Windows Home/Pro and supported releases. Do not delete unrelated snapshots or data.
5. Test negative paths: missing sibling executable (isolated copy of trusted requester only), unsupported drive, deliberately failed child test in a separate lab build, timeout, unavailable VSS provider. Inspect cleanup on each. Do not introduce adversarial binaries on a real PC.

## Remaining production integration

- Operation-specific broker consent with caller identity, authorized roots, handle-relative traversal, no arbitrary device paths, and per-volume source/destination disjointness.
- Snapshot ownership/lifetime and authenticated handoff across privilege boundary; streaming and durable commit before appropriate VSS writer completion, persisted provenance, correct component/volume selection and writer failure handling.
- Cancellation, crash recovery, provider/volume compatibility, multi-volume sets, ACL/ADS/link fidelity, USN fences and reconciliation, and actual profile/locked database restoration tests.
- Native build and QA, independent security review and physical transport remain mandatory. Lab fixture success is not production capability or GA certification.
