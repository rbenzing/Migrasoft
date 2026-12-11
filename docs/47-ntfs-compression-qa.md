# Ordinary NTFS compression fidelity and Windows acceptance (0.10.16)

Status: source implemented within the restricted scope below; native execution not verified. Requirements FS-012, FS-018, RES-016, NFR-010, partially advanced. No GA gate closed.

## Capture and restore contract

Ordinary Windows file capture authenticates `ntfs_compressed: true|false` alongside existing basic attributes and FILETIME timestamps. This is distinct from Zstandard encryption-container chunk compression. Old metadata has no field, so it remains readable and will not authorize an inferred compression change. Previous versions reject the new field; do not downgrade the repository reader. No new outer archive magic is needed because metadata validation fails closed in older readers.

The Win32 setter uses `FSCTL_SET_COMPRESSION` with `COMPRESSION_FORMAT_DEFAULT` or `COMPRESSION_FORMAT_NONE`. The call accepts a trusted ordinary regular-file destination, opens it exclusively, checks no hard-link aliases, reparse points, sparse allocation or named streams, and checks file identity, size and compression state on the handle and after reopening. Do not call it on unapproved live paths. Basic attribute writes remain separate and verify they do not change compression. The recovery engine checks local NTFS and the volume's file compression support flag before recovering compressed entries; verifies compression after basic metadata writes; and rehashes compressed or compression-changed output. Full, selective and existing restricted ACL recovery use the common metadata finish path. Completed selective receipts reject mismatched state without changing it. Incomplete restores may leave partial output; they do not imply success.

Compressed directory inheritance, sparse allocation layout, hard-link preservation, compressed or sparse named streams, compressed-file live merging, reparse/EFS/cloud-only files, general ACL or account reconstruction, and writer-aware VSS capture remain unsupported. No physical compression ratio or exact on-disk allocation guarantee. Trusted quiescent directories and native verification are mandatory. Existing normal captures with supported named streams do not authorize compression transitions if a destination has streams. New Windows manifests containing this metadata are not readable by older Migrasoft builds. The volume capability preflight is advisory and does not prove all filesystem/cluster-size policies allow compression.

Microsoft references: [FSCTL_SET_COMPRESSION](https://learn.microsoft.com/en-us/windows/desktop/api/winioctl/ni-winioctl-fsctl_set_compression), [Compression attribute](https://learn.microsoft.com/en-us/windows/win32/fileio/compression-attribute), [FILE_BASIC_INFO](https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-file_basic_info). Reviewed 2026-12-08.

## Native acceptance

Use disposable Windows 11 x64 Home and Pro VMs with local NTFS test storage and a non-elevated development account. Install MSVC x64 build tools, Rust stable MSVC, Node 22, WebView2 and PowerShell. Review source and dependencies before executing. No real user data. Use a VM checkpoint. The tests create only synthetic files.

- `cargo test -p migrasoft-winfs compression_roundtrip_preserves_file_and_rejects_aliases`: native compression/decompression, byte equality, hard-link and ADS rejection.
- `cargo test -p migrasoft-core windows_compressed_file_archive_and_selective_roundtrip`: compressed-source capture, portable archive export/import, full and selective recovery, readback and unchanged-content completed-receipt rejection after changing compression state.
- `cargo test --workspace`: cumulative native tests, including new typed manifest validation. Test on separate compatible and incompatible destination volumes; unsupported destination must be rejected without a successful recovery receipt. Test ACL-bearing recovery independently with the synthetic fixtures and examine the DACL after compression changes.

## Windows QA evidence collection

From an ordinary non-elevated x64 MSVC developer shell in a disposable VM, with dependencies available:

```powershell
powershell -NoProfile -File .\scripts\windows-qa.ps1 -PrepareDependencies -VssLabBuild
```

`-PrepareDependencies` explicitly permits npm and Playwright downloads; Rust build tools may also need dependency-registry access. Omit the option if dependencies and browser are already available. Optional `-Mutation` runs cargo-mutants if installed; `-VisualCompare` requires approved reference screenshots. Do not run the test harness elevated. It builds the portable EXE using a fresh target directory by default; `-SkipPortableBuild` records an explicit skip. The VSS option compiles the lab requester and Rust fixture only; never creates a snapshot. `qa/native-<UTC timestamp>/` contains logs, results.json, selected source input hashes, generated lockfiles and, if produced, the unsigned executable SHA-256. Full native artifact, build logs and output are not automatically released or certified. Inspect results and send them back for debugging and gate evaluation; do not share credentials or real profile paths. Running this script does not authorize production use, code signing, full release validation or live profile restoration. The separate elevated synthetic snapshot procedure in `docs/38-vss-repository-lab.md` remains required.

## Current results

199/199 independent Python reference tests across 36 suites passed. These are independent models, not Win32 or Rust execution. 275 Rust test functions authored. Native Rust compiler, Cargo, PowerShell and Windows lab unavailable in the current container; no native compilation, native test result, portable executable, physical USB4, mutation score, full TypeScript typecheck or visual acceptance evidence. Do not label this feature verified or declare feature freeze. All 25 GA gates remain open.
