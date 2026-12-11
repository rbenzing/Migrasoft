# Snapshot volume preflight and bounded USN observation (0.10.9)

**Status:** source implementation only. No native test run and no new GA gate verified. The preflight never creates a snapshot, opens a shadow device or launches an elevated worker. The journal reader does not authorize skipped file reads or advance persisted backup cursors.

## Implemented

- `migrasoft-winfs::volume`: query the normalized GUID-form final path and filesystem information from a live directory handle via `GetFinalPathNameByHandleW` and `GetVolumeInformationByHandleW`. Query drive type for the returned GUID root. Reject malformed GUID paths and truncated buffers.
- `migrasoft-core::snapshot_plan`: require ordinary local absolute directory paths, checked ancestors, non-elevated process token, held directory handle and repeated file/volume identity checks. Reject invalid relative components. The initial conservative candidate rule requires a fixed NTFS source and a different local NTFS destination; matching GUIDs or matching serials are rejected. Serial collisions can reject legitimate candidates. This rule is for snapshot preflight only; it does not remove any existing backup storage feature or change the final requirements. The destination is an existing directory, not necessarily an authenticated repository. No permission to read other users' files or system data is implied. The GUI exposes a read-only candidate report, not an approval token or snapshot creation action.
- `migrasoft-winfs::usn::observe_range`: bound the live interval to 128 pages and 100,000 scanned records, reject invalid intervals, stalled cursors, out-of-order/out-of-page records and over-budget reads. Count records strictly before the requested fence and deduplicate numeric file identities. Records returned at/after the fence are excluded from the summary but counted toward resource limits. `observe_live_range` checks retained history and journal identity before and after reading; each native page also checks journal continuity. The `usn_probe` example accepts `--range`; no filenames or identities are printed.
- Rust contract tests, mock browser workflow test, independent reference checks and CI wiring. No new dependencies or archive format changes.

## Windows acceptance procedures (not executed)

1. Build with the Windows MSVC Rust target. Start the unsigned preview only in a disposable test environment, without elevation. Open App inventory > Snapshot volume preflight. Select an existing ordinary source directory on a fixed NTFS drive and a separate local NTFS destination directory. Compare reported GUID paths, filesystem, file identity and serial with independently observed Windows volume data. Confirm no snapshots were created and no data changed. A candidate result is not a VSS support check.
2. Repeat using two directories on the same volume, a removable source, exFAT destination, UNC path, reparse-point ancestor, missing directory, invalid relative components and an elevated process. Same volume/non-NTFS/removable source must not be eligible; unsafe/unavailable paths and elevated execution must fail. A distinct volume that shares a serial must be rejected conservatively. Exercise aliases, simultaneous rename attempts and drive remapping; record any inconsistencies. The path checks are not a complete race-resistant authorization boundary.
3. In a disposable NTFS VM with an existing USN journal, run `cargo run -p migrasoft-winfs --example usn_probe -- C --range` in an appropriately authorized shell. It observes the bounded currently retained range. Record successful counts or explicit errors (including exhaustion). No journal creation, deletion, or configuration. A large existing journal may exceed the budget; this must not become a successful partial result.
4. Compare observations against controlled synthetic changes and journal resets/wrap in an isolated lab. The observed `NextUsn` is a live high-water mark, not a VSS snapshot boundary. No capture or optimization is certified by the test. Do not reset a real workstation's journal for testing.

## Remaining production requirements

Operation-specific broker consent bound to exact selected roots, trustworthy process/account identity and revalidated handle-based containment; snapshot provider support; writer/component and volume-set coordination; broker-owned lifetime, cleanup and crash recovery; streaming authorized content into the encrypted repository without exposing general privileged file reads; production provenance; VSS-backed USN fence and full reconciliation, including rename/move, hard link and metadata semantics. Neither this preflight nor a live journal summary satisfies these requirements. Native compilation, independent security review and Windows acceptance remain mandatory.

Microsoft API references (reviewed 2026-12-08):
- [Volume management functions](https://learn.microsoft.com/en-us/windows/win32/fileio/volume-management-functions)
- [GetVolumeNameForVolumeMountPointW](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getvolumenameforvolumemountpointw)
- [AddToSnapshotSet](https://learn.microsoft.com/en-us/windows/win32/api/vsbackup/nf-vsbackup-ivssbackupcomponents-addtosnapshotset)
- [Working with reparse and mount points](https://learn.microsoft.com/en-us/windows/win32/vss/working-with-reparse-and-mount-points)
