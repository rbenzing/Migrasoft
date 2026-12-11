# 0.10.0 performance and compatibility

## Changes and invariants
- Ordinary backup allocates min(file length, 4 MiB), including zero bytes for empty files. Existing exact-read, growth check, keyed chunk digest, compression and encryption are unchanged. No new persistent plaintext cache.
- Restore selection uses exact path-component sets for selected roots and their ancestors; keeps manifest order and original reserved-name/duplicate checks. Complexity is bounded by path depth and set lookups rather than a per-entry scan across all selections.
- Fresh restore capacity uses fs2 available_space on the validated parent. Logical bytes include named streams; no reservation, overhead estimate, quota guarantee or support for resumed-capacity estimation. Free space can change; all write failures still propagate. This is a conservative check, not a proof that storage is sufficient.
- Archive export verifies every file, then verifies the exact ciphertext blob it emits rather than reopening the object after verification. ACL/Windows metadata is portable as authenticated opaque content; restore eligibility still applies to restore, not export. Existing MA01/MA02 formats and crypto limits are unchanged. No new filesystem compatibility claims.

## Actual native benchmark harness
`cargo run --release -p migrasoft-core --example repository_benchmark`

Disposable temporary directory only; generates 2,000 1 KiB files, 16 MiB repeating content and 16 MiB deterministic varied content. Times repository creation, first backup, unchanged incremental, verify, export, import and restore; verifies all restored main file bytes. Emits JSON and asserts unchanged backup adds zero chunks. Run on both native Windows x64 and Linux via manual CI workflow. Record OS, build, device, filesystem, free space, CPU, RAM, power settings, cache state, executable hash, three or more runs; compare median and variation. This fixture is not a million-file/16 TB or throughput certification. Test large and mixed file sets, physical USB4, VSS, external storage and SMB separately. No results from Rust execution in this package.

References: https://docs.rs/fs2/0.4.3/fs2/fn.available_space.html ; https://doc.rust-lang.org/stable/std/io/ .

## Release blockers
4 MiB manifests, 20,000 entries, 50,000 chunk references, 10,000 generations; no USN integration, VSS-backed backup, ACL restore, full profile merge, automatic installer or vendor restore. No full Windows Backup parity. No native compilation or actual benchmark, visual or mutation test run. Remain blocked before feature freeze.
