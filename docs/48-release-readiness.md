# Restore safety and evidence-bound release readiness — 0.10.17

> Version policy update (0.10.55). This document records the 0.10.17 evidence workflow. Current version criteria are in [PHASE-TRACKER.md](PHASE-TRACKER.md).

## Runtime changes

Scope: dedicated ordinary recovery, FS-018, RES-013/014/016 and NFR-010. The verifier checks file length, digest, ordinary file type, identity and link count. Windows uses a non-write/delete-sharing content handle, rejects unsupported attributes and verifies named streams; Unix validates inode/device/link count before and after reading. Matching external hard links are not valid independent recovered files. During the existing atomic staging publication, remove the owned temporary name before requiring link count one. An interruption between hard-link publication and staging-name removal is deliberately fail-closed, requiring manual investigation; no external links are deleted. New files and existing recovery files use the same check. This narrows hazards, not a guarantee against hostile concurrent directory modifications. Do not use untrusted, writable staging trees. Directory streams, sparse allocation and compressed-directory inheritance remain unsupported. No archived permissions applied by the ordinary path. The directory/file-count check includes empty directories. Selective restore journals reject unknown entries, invalid pending names and nonregular files. Valid remnants remain reported and untouched; they may contain plaintext and require manual secure handling. Full restore now verifies the entire output before deleting the incomplete marker. No archive format change.

Native tests added: `selective_resume_rejects_alias_even_when_content_matches`, `selective_resume_rejects_unknown_journal_remnant_without_deleting_it`, `selective_completed_receipt_requires_empty_directories_too`. These are authored, not executed here. The prior pending fixture now uses a real protocol-format name. Existing reference results are independent of the native implementations.

## Obtain native evidence now

Use a disposable Windows 11 x64 Home and Pro lab, non-elevated x64 MSVC developer shell, with Python 3.11+, Rust stable MSVC, C++ build tools, Node 22, WebView2, and approved dependencies. Review source before execution. Run this initial discovery/build/test pass:

```powershell
powershell -NoProfile -File .\scripts\windows-qa.ps1 -PrepareDependencies -VssLabBuild
```

This permits dependency downloads, builds the workspace and portable executable, runs available native tests and mock browser workflows, and compiles the VSS fixture (does not create a snapshot). Logs are under `qa/native-<UTC timestamp>/`. No live migration, installer execution, signing or privileged testing in this harness. Inspect compilation/test failures before attempting real migration. Source-before.json fingerprints source files, tests and configurations; generated output and mutable status docs are excluded. Lockfiles are separately captured. The evidence index records actual output hashes and rejects source changes during the run. Keep the original source tree and evidence. Do not include secrets or personal profile data in logs. Copy only reviewed logs/lockfiles and the unsigned EXE if needed; the full build target is not necessary.

After dependency review and creating approved visual baselines, install cargo-mutants in the disposable lab. Use this separate strict mode on each required Windows edition:

```powershell
powershell -NoProfile -File .\scripts\windows-qa.ps1 -PrepareDependencies -VssLabBuild -VisualCompare -Mutation -ReleaseEvidence
```

Strict mode requires all three reviewed, existing lockfiles and checks they remain unchanged. The Rust test/lint and broker-check commands use `--locked`. The Tauri build remains the normal portable build path; unchanged lockfile hashes alone do not prove dependency provenance or reproducibility. No strict run is currently possible from the package as supplied: lockfiles and approved visual baselines have not been obtained. The native evidence script verifies the exact current source/lockset, unique gate records, nonempty successful Rust test output, matching log hashes, edition/build, requested mutation/visual flags and portable executable hash. A matching bundle is **ready for review**, not certified. The evidence is locally generated, unsigned and can be fabricated; independently examine the actual logs and artifacts, mutation scores, skipped tests, visual evidence, native integration fixtures and hardware results. The verifier is not a remote attestation mechanism. It cannot establish a genuine Windows run from hashes alone.

```powershell
python .\scripts\release-evidence.py check --evidence .\qa\native-YYYYMMDD-HHMMSS
python .\scripts\release-evidence.py status
```

`status` reports the remaining validation items and exits successfully for a valid register. The phase guard checks required product code separately. Mark an item VERIFIED when its acceptance evidence exists.

## Still mandatory

Production VSS and privileged authorization, broader ACL/inheritance/account reconstruction, Windows Backup catalog parity, application/developer adapters, hard-link/sparse/stream fidelity, snapshot-fenced USN, discovery/interface binding/physical USB4, native unit and integration testing, visual/accessibility/mutation/fuzz and security review, durability/performance, reviewed lockfiles/SBOM, signing and independent release acceptance. Actual source ceilings (20,000 entries, 4 MiB manifest and 50,000 chunk references) are far below original high-scale targets and still need engineering. No requirement removed. All 25 GA gates remain open. No executable or production release created here.
