# 0.10.18: bounded NTFS sparse allocation fidelity

**Status: source implementation; native build and acceptance NOT RUN.** GA remains blocked. Requirements FS-011/018, BAK-007, RES-016, NFR-010 partially advanced. This is not feature freeze.

## Format and invariants

- Existing `BasicTimes` metadata gains optional `sparse_ranges`: canonical nonempty half-open *allocated* intervals `[start,end)` in logical file bytes, sorted, nonoverlapping and nonadjacent. An empty array means explicitly sparse with no reported allocated bytes. Absent field means no asserted sparse map, as in old manifests. Only ordinary uncompressed single-link files without named streams are eligible. Bounds: 4,096 raw ranges per query, signed 64-bit offsets, logical EOF, existing generation/manifest/reference limits. New sparse-bearing manifests require 0.10.18 or newer. Prior manifests remain readable. No mixed-version access.
- Use Win32 `FSCTL_QUERY_ALLOCATED_RANGES` on a live read handle; reject overflow/partial results rather than silently truncate. Clip the last allocated interval to logical EOF and coalesce adjacent intervals. Query again after reading; reject allocation or identity changes. Keep directory guards throughout recursive walk, and re-open file/directory paths for identity checks. No VSS fence, complete handle-relative traversal or cross-volume guarantee.
- The normal fixed-chunk logical content remains intact. Verify zeros in unallocated ranges on capture, verification, import, export and every content-stream restore. Authenticated but inconsistent maps do not authorize destructive deallocation. This is not a hole-only transfer optimization.
- Fresh dedicated restore checks local NTFS `FILE_SUPPORTS_SPARSE_FILES` and full logical capacity. Restore logical bytes first; then under an exclusive handle confirm the holes contain zeros, use `FSCTL_SET_SPARSE` and `FSCTL_SET_ZERO_DATA`, flush and compare the OS-reported allocation map. Finish basic attributes/timestamps and check content again. Completed selective recovery receipts are verify-only. Ordinary dense entries reject unexpectedly sparse destination aliases. Protected ACL recovery uses the shared metadata finish, subject to its original constraints. Live profile merge does not support sparse restoration.
- This preserves reported allocation intervals where supported, not physical sectors, cluster layout or allocation efficiency. Different volume granularity, a fragmented map exceeding the bound, unsupported filesystems, compressed/sparse combinations, directory storage attributes, named streams on sparse files, or failed readback stop the operation. A failed restore can leave incomplete output; do not treat it as a successful backup/restore. Existing trusted quiescent-tree restriction remains.

## Native acceptance (mandatory, not executed)

Use a disposable Windows 11 x64 Home/Pro lab on ordinary local NTFS. Run the complete build harness first. Then run `cargo test --workspace windows_sparse -- --nocapture`. Tests create disposable files with aligned ranges, reject nonzero holes before any modification, capture a sparse file, verify manifest/content, export/import, restore full and selected files and reject a dense replacement during completed receipt verification. Also validate protected ACL recovery on a disposable profile, unsupported allocation granularity and fragmented maps, all-hole and empty files, crash/restart and path changes during capture. No source-data mutation or real-profile tests until reviewed. All native acceptance remains open.

## API research

- Microsoft, Sparse File Operations: https://learn.microsoft.com/en-us/windows/win32/fileio/sparse-file-operations
- Microsoft, FSCTL_QUERY_ALLOCATED_RANGES: https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ni-winioctl-fsctl_query_allocated_ranges
- Microsoft, FSCTL_SET_SPARSE: https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ni-winioctl-fsctl_set_sparse
- Microsoft, FSCTL_SET_ZERO_DATA: https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ni-winioctl-fsctl_set_zero_data

Native source has not been compiled. Independent Python checks are model/reference checks and must not be substituted for native Windows evidence.
