# Migrasoft progress

Implementation progress for Migrasoft, moved out of the README. Related records:

- [Phase tracker](docs/PHASE-TRACKER.md) — canonical phase-level feature completion.
- [Session handoff](docs/SESSION-HANDOFF.md) — compact current baseline and critical path.
- [Validation register](qa/release-blockers.csv) — testing, review and release acceptance.
- [Changelog](CHANGELOG.md) — per-version release notes.

## Status

**Version policy.** Version `1.0.0` means the scoped product code is complete. The [phase tracker](docs/PHASE-TRACKER.md) records feature completion. The [validation register](qa/release-blockers.csv) records testing, review, and release acceptance independently.
Apache-2.0 | 2026-12-11 | **NOT GA. Test data only. No compiled executable.**

This cumulative source preview advances the feature-completion work without implying completion of earlier transport or Windows-native milestones. It preserves the design and feasibility prototypes from 0.0.2/0.0.3. The round-two requirements are working assumptions, not individually confirmed selections.

**Compact continuation:** `docs/SESSION-HANDOFF.md` contains the current baseline and critical path; historical details remain in the tracker.

## Local build verification — 2026-12-11

First native build of 0.10.72 on a Windows 11 x64 developer machine (build 26300), using Rust 1.100.1 (MSVC), Visual Studio Community 2026 with the C++ workload, Windows SDK 10.0.26100 and Node.js 24.

- Frontend `tsc` and `vite build` pass; all 51 Playwright UI tests (mocked native IPC) pass.
- `cargo clippy --workspace --all-targets -- -D warnings` is clean.
- `cargo test --workspace` passes after the fixes below. `windows_directory_compression_roundtrip_and_completed_resume_verifies` had also failed in CI on the Windows Server runner.
- Fixed: a named data stream created inside a compressed directory inherits compression, and compressed named streams are unsupported. Restore therefore could not recreate a backed-up uncompressed stream in a compressed folder. Restore now clears inherited compression on each new, empty stream before writing it (`migrasoft_winfs::clear_inherited_stream_compression`). The test fixture had hit the same inheritance, so it now builds its uncompressed file and stream outside the compressed directory.
- The Tauri release build produces `Migrasoft_0.10.72_x64-setup.exe` (NSIS), and `migrasoft.exe` opens a responsive window.
- 37 of 44 Python reference scripts pass on Windows. The other 7 depend on the environment: three need symlink privilege, two keep a SQLite file open during temporary-folder cleanup, and two are Linux-only by design. CI runs them on Linux.
- Fixed: `labs/vss/requester.cpp` included `vsbackup.h` before `vswriter.h`, so the production VSS build failed. Two Windows repository tests were brought in line with documented behavior: complete hard-link groups are preserved since 0.10.62, and permission capture rejects `\\?\` paths.
- Added the tag-driven release workflow (`.github/workflows/release.yml`).
- Node.js 24: CI and the README now use Node 24, which is what the local build above ran on. `@types/node` moves to `^24`, and the GitHub Actions move to the majors that run on the Node 24 runtime (`checkout@v7`, `setup-node@v7`, `setup-python@v7`, `upload-artifact@v7`, `download-artifact@v8`), which removes the Node 20 deprecation warnings. None of their breaking changes affect these workflows. A clean `npm ci`, the type check and build, all 51 UI tests and `npm audit` (0 vulnerabilities) pass locally on Node 24. The validation workflow passes in full on CI at commit `0415f3a` with the new action versions and no warnings. The release workflow has not run yet, so its `download-artifact@v8` publish step is untested until the first version tag. Not upgraded: Playwright 1.65.2 to 1.66.0 (a minor update within the allowed range), Vite 6 to 8 and TypeScript 5.9 to 7, because Node 24 does not require them.
- CI status: the validation workflow passes in full at commit `6adeaa8` (Rust tests and clippy on Linux and Windows, the VSS lab build and its repository pipe smoke test, the reference scripts, the browser UI tests and the Windows app build). At `00cfd22` only `vss-lab-build` failed: its compilers and `cargo` build succeeded, then the lab scripts failed at `Get-FileHash`, because Windows PowerShell started from the runner's PowerShell 7 step inherits its `PSModulePath` and cannot load that cmdlet. The step now runs the scripts with `pwsh`, prints the runner's MSVC and SDK versions, and repeats the first compiler errors as annotations.
- Dependency review (2026-12-13): both Cargo lockfiles and `package-lock.json` are committed and CI builds use `--locked`. `deny.toml` now defines the policy, and a `dependency-policy` CI job runs `cargo deny` on both Cargo workspaces. All 106 and 468 third-party crates use permissive licences (the 5 MPL-2.0 crates in the desktop app are file-level copyleft), and every source is crates.io. The first run found two advisories, both fixed:
  - RUSTSEC-2026-0459: the bundled SQLite in `rusqlite` 0.37 (SQLite before 3.54.0) can return uninitialized memory when a database is opened next to a crafted `-wal` file. `rusqlite` moves to 0.44 (`libsqlite3-sys` 0.41). Reading `PRAGMA page_size` and `page_count` now goes through one helper that rejects negative values, because `rusqlite` no longer converts to `u64`.
  - RUSTSEC-2026-0009: stack exhaustion in `time` 0.3.45 when parsing RFC 2822 input, reached only through `rcgen`. Updated to 0.3.55.
  - Consequences: the declared minimum Rust is now 1.89 (`rusqlite` 0.44 requires it), which enables newer clippy lints; the 13 flagged parser sites and the clippy auto-fixes in core are behaviour-preserving (`is_multiple_of`, `as_chunks`, let-chains). The crates are marked `publish = false`. Duplicate transitive crate versions are reported as warnings only.
- SBOM: the `dependency-policy` CI job now generates two CycloneDX 1.5 SBOMs on every run and fails if either is empty or malformed: the Rust crates of the desktop app for the Windows target without build-only crates (285 components, including both library crates and the patched `libsqlite3-sys` 0.41.0), and the 4 production frontend packages. A release attaches both, checksummed in `SHA256SUMS.txt`. The Rust SBOM may include compile-time crates such as `tauri-codegen`, so it over-approximates what is in the binary. Not yet exercised by a release tag.
- Named streams on compressed and sparse files (2026-12-13, not yet versioned): backup, the compatibility scan, export and import, full and selective recovery now handle a file whose unnamed stream is compressed or sparse and which also has named streams. The manifest format is unchanged. A named stream that is itself compressed or sparse is still refused with an explicit message. Three new Windows fixtures and an updated Python reference cover it; clippy and all workspace tests pass locally. See `docs/103-named-streams-with-storage.md`. No version bump was made.
- Accessibility checks (2026-12-13): `@axe-core/playwright` runs WCAG 2.1 A and AA rules on all four operation tabs in the light and dark schemes, and after each of the 51 mock-browser workflow tests, so result, consent and error states are covered. The first run found no violations (20 rules over 329 elements on the initial page); a throwaway test confirmed that axe reports an injected missing image description, button name and input label. The mock native layer moved into `apps/desktop/tests/mock-ipc.ts` and the axe settings into `axe.ts`, shared by the specs. CI picks these up through `npm run test:ui`. Automated rules cover only part of accessibility: manual keyboard and screen-reader review, native rendering and high-contrast modes remain open.
- Parser robustness tests (2026-12-13): the FILE_STREAM_INFO, USN query and page, token privilege and SID, and IPv4 table parsers each get 40,000 deterministic inputs per run: random bytes plus mutated copies of valid input (bit flips, overwritten or extreme fields, inserted and deleted bytes, truncation). The tests require no panic and check that everything a parser accepts keeps its own guarantees (unique stream names, USNs in range and increasing, no duplicate privileges, sorted unique interfaces), and they fail unless both accepting and rejecting occur. They found no defects. Removing a bounds check from the stream parser on purpose made the test panic at once. They use a small in-tree generator (no new dependency) and run on Linux and Windows CI, except the token and IPv4 tests, which are Windows only. This is not coverage-guided fuzzing.
- Core parser robustness tests (2026-12-13): the same approach now covers four parsers in `migrasoft-core` that read unauthenticated or semi-trusted bytes: the peer transfer offer, the binary security descriptor (and its hex form), the Docker image archive reader, and the Git reference list. The peer test also asserts that an offer is never accepted unless the invitation token matches; disabling that comparison on purpose made it fail at once. The Docker test presents the true SHA-256 of each mutated archive so that parsing is reached, and requires every accepted archive to normalize into one that validates again. The generator is shared through a `test-support` feature of `migrasoft-winfs`, enabled only for tests as a dev-dependency of `migrasoft-core`; `cargo deny` still passes. No defects found. Not covered: the `.migra` archive framing and import path, which read files, and encrypted manifests, which are authenticated before they are parsed.
- Release dry run and Dependabot (2026-12-13): the Release workflow can now be started by hand from the Actions tab. A manual run skips the tag-to-version check, does everything else, and uploads the installer, SBOMs, checksums and release notes as a `release-preview` artifact; only a tag push creates a release. This lets the release pipeline (installer build, SBOM attachment, `download-artifact@v8`) be exercised before the first tag, but it has not been run yet, so the first manual run is still needed. `.github/dependabot.yml` opens grouped weekly update pull requests for GitHub Actions, both Cargo lockfiles and the npm packages.
- Mutation testing (2026-12-13): `cargo-mutants` 27.1 on the pure parsing and validation functions of `migrasoft-winfs` (stream listing, USN query and page, FILETIME and attribute checks; 140 mutants) first caught 94 of 137 viable mutants (69%). The 43 misses showed that `valid_filetime` and `valid_basic_attributes` had no direct tests and that the exact buffer and record-count limits, the alignment of the next-record offset, equal USN cursors, a name ending exactly at the record end and the ordering of several records in one page were untested. Seven new tests cover those cases and raised the result to 125 of 137 (91%). The 12 remaining misses were each analysed and are equivalent changes that no test can detect: a second check rejects the same input (the repeated `len < HEADER` check, a record of exactly 60 bytes that has no room for a name, a next offset past the buffer that fails the slice, or one that would put a NUL into a name), or the code cannot be reached (16,384 records do not fit in 1 MiB). Only these functions were measured; the rest of the workspace has no mutation score, and the on-demand `mutation` CI job still runs the whole workspace.
- Mutation testing of the core parsers (2026-12-13): the same method on the parsers of untrusted input in `migrasoft-core`, run with each module's own tests. The security descriptor parser first left 49 of 156 viable mutants alive; after boundary tests (every header, ACL and ACE field, the 1024-entry and 65,536-byte limits from both sides, the layout rules for overlapping owner, group and ACL) 182 of 207 were caught, and a later round (identity-choice limit, inherited-entry warning, `Snapshot::validate`) left none alive in the changed functions. The Docker archive parser went from 78 of 108 to 133 of 151 caught, then to none alive in the changed functions; the Git reference parser from 25 of 29 to all caught. Each rejection is asserted by its message, so one redundant check cannot stand in for another, and limits near 16 GiB are proven without I/O by a reader that reports a length but fails every read. `Snapshot::validate` no longer repeats the length and hex checks of `decode_descriptor`, and the canonical archive size arithmetic is the pure function `canonical_len`, so its 16 GiB and 8 GiB limits are tested with plain numbers. For `git_migration.rs`, checks that run before Git starts (paths, bundle hashing and opening, approvals, the reviewed digest, staging directory, repository layout with a placeholder executable) took the file from 69 survivors to 12.
  - Survivors analysed as equivalent or not testable here: the `encode_sid` authority and subauthority limits (earlier validation admits only SIDs that cannot exceed them); `|` against `^` after a shift, and `<` against `<=` on a 20-byte descriptor or an 8-byte ACE that the following offset or size check rejects anyway; the length, parity and character pre-checks in `decode_descriptor`, which `hex::decode` repeats; loops that stop terminating under mutation, reported by cargo-mutants as timeouts; the Windows-only `capture` race check and local-drive check, which need a concurrent writer or a network drive; the `cfg(not(windows))` stub; the elevation check, which passes whenever tests run unelevated; the 16 GiB bundle limit, which needs a 16 GiB file; the bundle changed-during-read checks, which need a concurrent writer; the Git process runner (timeout, 2 MiB output cap, exit status) and the steps after Git has run (`bundle list-heads` comparison, `rev-parse`, bundle re-hash, reference counts), which need a trusted Git and are covered by the ignored `native_bundle_roundtrip` tests; and an I/O error other than not-found when probing for alternates, which Windows reports as not-found.

- Dependency upgrades (2026-12-13), made from the seven open Dependabot pull requests and tested together: `aes-gcm` 0.10 to 0.11, `sha2` 0.10 to 0.11, `hkdf` 0.12 to 0.13, `argon2` 0.5 to 0.6, `getrandom` 0.2 to 0.4, `zstd` 0.13 to 0.14, Vite 6 to 8 and TypeScript 5.9 to 7. Dependabot proposed these one at a time and each Rust PR failed: the RustCrypto crates must move together because they share trait versions, the desktop crate has a second lockfile that the PRs did not update (the `dependency-policy` failures), and `getrandom` renamed its function. The code changes are `getrandom::fill`, an explicit zero-nonce helper in place of the deprecated `Nonce::from_slice` (each object has its own derived key, so a fixed nonce is never reused with a key), and `src/vite-env.d.ts`, which TypeScript 7 needs for the CSS import. The stored known-answer vectors for the object encryption and the Argon2id key derivation pass unchanged, so existing repositories stay readable. Verified locally: clippy, all workspace tests, `cargo deny` on both lockfiles, both VSS lab examples, the full desktop build, the type check and build, all 59 UI tests and `npm audit` (0 vulnerabilities). `@types/node` stays at 24 to match the Node 24 runtime; Dependabot is told to skip its major updates until Node itself is raised.

## Increments

**0.10.72:** Review Windows Backup settings coverage on the destination, compare archived observations, and restore additional approved input and accessibility preferences. See `docs/102-windows-settings-coverage.md`.

**0.10.71:** Create one VSS snapshot set across multiple approved NTFS volumes and include eligible writer components in a copy backup. See `docs/101-vss-snapshot-sets.md`.

**0.10.70:** Back up an approved folder from a temporary Windows VSS snapshot into an existing encrypted repository. See `docs/100-vss-folder-backup.md`.

**0.10.48:** The QA pass fixes colliding desktop workflow keys and a Windows consent-test compile blocker. It also aligns the Win32 file-open declarations and records the dependency locks used for qualification. See `docs/79-project-code-qa.md`.

**0.10.47:** The isolated Windows broker lab independently checks a fixed synthetic scope and returns an elevated native Yes or No decision bound to the original challenge and scope. See `docs/78-vss-broker-review-lab.md`.

**0.10.46:** An opt-in Windows UAC transport lab echoes a fixed challenge and scope digest across the pinned named pipe, using a distinct operation and the existing peer identity checks. See `docs/77-vss-broker-transport-lab.md`.

**0.10.45:** The VSS approval lab now consumes a fixed decision record bound to its pending challenge, caller, source census and repository identities. See `docs/76-vss-plan-bound-decision.md`.

**0.10.44:** The non-elevated VSS approval lab can display the exact source and repository in a Windows consent dialog. Only an affirmative response can proceed to revalidation and writer-lock acquisition. See `docs/75-vss-native-consent-review.md`.

**0.10.43:** Windows CI now builds and runs a synthetic smoke test through the actual repository pipe and timestamp restore, without creating a VSS snapshot. See `docs/74-windows-vss-pipe-smoke.md`.

**0.10.42:** The VSS evidence checker ties both Windows lab runs to the sealed build source and executable hashes, then checks writer, round-trip, and cleanup evidence. See `docs/73-vss-runtime-evidence-check.md`.

**0.10.41:** The synthetic VSS pipe carries creation and last-write FILETIME values read from the verified shadow file handles. The repository preserves these values in the encrypted generation and checks them after restore. See `docs/72-vss-fixture-timestamps.md`.

**0.10.40:** The VSS repository lab transfers the two verified synthetic payloads over a bounded anonymous pipe. Only the read end and the two output handles are inherited by the child. See `docs/71-vss-fixture-pipe.md`.

**0.10.39:** The fixed VSS repository child accepts only the two bounded synthetic payloads read from verified shadow handles. The requester validates tree shape and hands off bytes without a source path. See `docs/70-vss-byte-handoff.md`.

**0.10.38:** The VSS requester verifies the resolved shadow path and original NTFS file ID for each synthetic fixture directory and file. It retains all four shadow handles until the next writer check. See `docs/69-vss-fixture-descendants.md`.

**0.10.37:** The non-elevated VSS approval lab now checks access to a bounded live source tree and rechecks each observed directory and file identity during approval. See `docs/68-vss-source-tree-access.md`.

**0.10.36:** The VSS requester now checks each status report against both the writer instance and class IDs discovered in metadata, before and after synthetic repository capture. See `docs/67-vss-writer-identity.md`.

**0.10.35:** The disposable-VM VSS lab can deliberately refuse capture after confirming the synthetic shadow fixture. Acceptance requires explicit cleanup confirmation and unchanged independent inventories. See `docs/66-vss-failure-cleanup.md`.

**0.10.34:** The disposable Windows VSS repository acceptance runner collects requester logs and executable hashes, checks before-and-after shadow and fixture inventories, and records an explicit pass or failure. See `docs/65-vss-native-acceptance.md`.

**0.10.33:** The non-elevated VSS approval lab takes the existing repository writer lock only after validating affirmative consent and rechecks the binding and approval expiry with the lock held. See `docs/64-vss-writer-coordination.md`.

**0.10.32:** The non-elevated VSS approval lab retains the repository objects and commits directories, checks their resolved paths and identities, and reopens both with list and add-file rights before accepting approval. See `docs/63-vss-publication-directories.md`.

**0.10.31:** The non-elevated VSS approval lab authenticates the destination repository header and binds approval to its retained file identity and exact bytes. See `docs/62-vss-repository-binding.md`.

**0.10.30:** VSS preflight requires permission to add files and subdirectories at the destination. It checks those rights on existing directory handles, without creating test files or directories. See `docs/61-vss-destination-access.md`.

**0.10.29:** VSS preflight now requires directory-list access on the pinned source and fresh opens of the requested and canonical paths. It brackets directory observations with checks of the original non-elevated primary token. See `docs/60-vss-source-access.md`.

**0.10.28:** The read-only UAC diagnostic binds each endpoint to its observed Windows primary token and checks for token replacement or modification across the handshake. Local threads with impersonation tokens fail the diagnostic. See `docs/59-broker-token-continuity.md`.

**0.10.27:** The isolated VSS requester now binds an opened shadow fixture directory to the expected snapshot device and the live NTFS fixture file ID. It checks the snapshot properties and retained handle again after capture. See `docs/58-vss-fixture-provenance.md`.

**0.10.26:** Retained source/destination directory guards and repeated native identity observations; test-only non-elevated approval composition. No snapshot provenance or privileged execution. See `docs/57-guarded-snapshot-approval.md`.

**0.10.25:** Diagnostic broker primary-token checks on pinned process handles, same-account elevation only, repeated peer verification. No elevated snapshot capture. See `docs/56-broker-peer-identity.md`.

**0.10.24:** Test-only one-use VSS approval state binds exact caller and preflight observations, random challenge and monotonic expiry. No elevated execution. See `docs/55-snapshot-authorization.md`.

**0.10.23:** VSS lab writer census, post-capture writer recheck, partial-creation cleanup and job containment. Not production capture; native acceptance pending. See `docs/54-vss-lifecycle.md`.

**0.10.22:** Administrator-operated local standard account provisioning companion, disabled-first creation, SID-based group checks, explicit approval and interactive Windows profile initialization workflow. Not integrated or natively tested. See `docs/53-local-account-provisioning.md`.

**0.10.21:** Restricted protected ACL restoration now preserves exact supported explicit allow masks and directory propagation, with authenticated per-entry review and local NTFS preflight. No general inheritance, deny entries or native evidence. See `docs/52-protected-acl-rights.md`.

**0.10.20:** Metadata-aware current-user merge, supported sparse/compressed regular-file staging, no-replace handle rename and final output readback source. Existing objects remain untouched; no general rollback or native evidence. See `docs/51-merge-publication.md`.

**0.10.19:** Authenticated capture account provenance in personal-folder manifests; verified current-user source and destination mapping in live merge, pinned selected roots and source-bound preview. Legacy archives remain readable for dedicated recovery; identity-bound live merge requires a new personal capture. Native tests still outstanding. See `docs/50-profile-provenance.md`.

**0.10.18:** Bounded ordinary NTFS sparse-file allocation preservation in source; authenticated intervals, zero-hole validation, destination capability and allocation/content readback. Directory and file identity checks strengthened during capture. Native testing still blocked; not GA. See `docs/49-ntfs-sparse.md`.

**0.10.17:** Hardened dedicated recovery verification against matching-content hard-link aliases, unexpected journal entries and incomplete output trees; source-bound native release evidence and feature-freeze guard. All native gates remain open. See `docs/48-release-readiness.md`.

**0.10.16:** Ordinary NTFS file compression capture and dedicated recovery source, native destination capability checks and expanded Windows QA evidence collection. Compressed directories, sparse files and compressed named-stream combinations remain unsupported. New Windows file metadata requires 0.10.16 or later; native validation is outstanding. See `docs/47-ntfs-compression-qa.md`.

**0.10.15:** Read-only compatibility scan, fail-closed sparse/compressed source capture, and paginated authenticated generation comparison. No format change or VSS/USN acceleration. See `docs/46-backup-review.md`. Native testing remains outstanding.

**0.10.14:** Direct retired-generation archive export and typed-ID permanent retired-manifest purge source. No chunks deleted by purge; separate fresh orphan cleanup required. Trusted quiescent local repositories only; see `docs/45-retired-purge.md`. Native validation remains outstanding.

**Current progress:** `docs/PHASE-TRACKER.md` is the canonical living tracker. See `docs/16-broker-lab-alpha.md` for opt-in UAC diagnostic, `docs/15-privilege-vss-lab-alpha.md` for the new isolated VSS requester and token diagnostic, `docs/14-winfs-alpha.md` for native filesystem behavior and `docs/13-preference-restore-alpha.md` before testing preference writes.

## Implemented in source (native execution not yet verified)

- 0.10.13: restricted local powered-off Hyper-V VM export and new-ID copy import, deterministic export tree digest, trusted explicit input and destination, inventory and disk-path readback; no automatic startup. Native validation pending. See `docs/44-hyperv-migration.md`.
- 0.10.12: experimental single-image Docker restore, archive SHA-256/config/layer digest validation, canonical untagged staging, local daemon registration and image-list comparison. Only trusted uncompressed layers and supported outer USTAR headers; no native validation. See `docs/43-docker-image-recovery.md`.
- 0.10.11: explicit local Docker image export by full SHA-256 ID via Windows named pipe, isolated CLI config, bounded streaming to a new TAR, SHA-256 readback, and desktop integration; Git SHA-256 bundle support. Docker loading remains manual. See `docs/42-docker-image-export.md`.
- 0.10.10: explicit trusted local Git bundle creation and SHA-256-verified bare mirror recovery; compare refs, run strict object checks, remove source remote, no checkout. See `docs/41-git-migration.md`.
- 0.10.9: read-only handle-derived snapshot volume candidate preflight and bounded multi-page live USN observation; no production snapshot, elevation authorization or file skipping. See `docs/40-snapshot-preflight-usn-range.md`.
- 0.10.8: restricted protected single-root tree recovery, whole-tree ACL policy validation, exact approval, creation-time private directory/file DACLs, parent and entry identity checks, final content and child-set verification. No general ACL or live merge. See `docs/39-private-acl-tree.md`.
- 0.10.7: isolated SDK requester and opt-in Rust synthetic shadow-device tree capture, verified encrypted repository/archive round-trip lab, fixed child lifetime and cleanup checks. No production VSS broker or desktop capture. See `docs/38-vss-repository-lab.md`.
- 0.10.6: restricted protected single-file ACL recovery into a newly created private directory under the verified current user profile. Creation-time protected DACL, explicit owner/group mapping, authenticated preview, descriptor/content readback. General ACL application remains incomplete. See `docs/37-private-acl-recovery.md`.
- 0.10.5: explicitly named missing or unauthentic active generation repair from a matching donor, including missing/damaged chunk recovery and preservation in quarantine. Authenticated manifests and retired generations are protected; verify all donor and target content before publication. See `docs/36-manifest-recovery.md`.
- 0.10.4: read-only native NTFS USN journal query and bounded V2 record reader with isolated lab example; synthetic protected-DACL native test; explicitly authorized SHA-256-bound standalone SQLite recovery into a new directory. See `docs/35-native-closure.md`. No USN-based skip, live ACL writes, or VSS integration.
- 0.10.3: MPA2 explicit fresh-invitation resume, verified donor repair with quarantine, restricted current-user non-overwrite known-folder merge, read-only translated ACL reconstruction, and interactive dependency-ordered MSI batch. See `docs/34-critical-path.md` for limits and acceptance. Run `scripts/windows-qa.ps1` on a prepared lab to collect build/test evidence.
- Explicit single-package interactive MSI installation: independent SHA-256, exact product identity, cached Windows trust policy, embedded Cabinet declarations and visible-product preflight; retained deny-write/delete handles and post-install registration/version check. Third-party installation can modify Windows, prompt for elevation, or use the internet. No automatic retry, uninstall or rollback; use disposable VMs only.
- SQLite online backup to a fresh local directory using a bundled SQLite engine; bounded backup steps, standalone database finalization, `quick_check`, SHA-256 and subsequent encrypted developer-export capture. Output is plaintext until encrypted; no arbitrary SQL execution UI.
- Current-process token SID/profile-root inspection and native directory-identity comparison against ProfileList; read-only candidate evidence, not general SID translation or live restoration.
- Native IPv4 interface inventory and conservative best-route preflight before and after peer connection establishment; receiver free-space check and Windows source file deny-write/delete sharing. Not physical-interface pinning or discovery; MPA2 adds explicit retry. See `docs/33-completion-workstreams.md`.
- Separate hash-bound cache-only Authenticode policy review of local MSI files, with exact Windows trust status and no execution authorization. Experimental current-user WSL TAR export and explicit new WSL 2 import, independently reviewed SHA-256 and registration readback. No automatic boot or unregister. See `docs/32-native-migration.md`.
- Multi-generation recovery into separate dedicated folders; authenticated job plan, persistent per-step receipts, restart inspection, pause at generation boundaries, explicit non-destructive abandonment, bounded backup explorer. See `docs/30-recovery-workflow.md`. No general rollback or live system writes.
- Typed, explicitly selected developer export bundles for WSL, Docker, OVA, logical databases, SQLite, Git, toolchain manifests and IDE settings; SHA-256 review, encrypted capture, verified manual staging. Apart from the separate WSL and SQLite workflows, vendor exports/imports and consistency verification remain incomplete. See `docs/29-developer-exports.md`.
- Exact-version dependency review, local MSI encrypted bundle capture with independently supplied SHA-256 and native read-only MSI property validation, manual review staging. Staging itself does not authorize installation. A separate, explicit interactive MSI workflow now rechecks trust and identity; dependency-driven unattended execution and functional verification remain incomplete. See `docs/28-installer-milestone.md`.
- Settings schema v2: 27 fixed capture rules, 15 candidate writable rules, legacy schema v1 reads, canonical numeric-string restoration, conservative policy guard, backend-provided UI eligibility. See `docs/27-settings-milestone.md`.
- Experimental opt-in tree backup captures supported owner/group/DACL descriptors beside content, including the named root. Inspect archived entries and review SID mappings. Ordinary full/selective tree restoration remains blocked for these generations; the new single-file protected recovery supports only a narrow subset. Normal folder backup is unchanged. See `docs/26-tree-permissions.md`.
- Standalone encrypted owner/group/DACL snapshot for one ordinary local entry; strict basic ACE parser and explicit SID mapping preview. Does not apply ACLs; ordinary folder backups do not capture ACLs. See `docs/25-permission-preview.md`.
- Bounded regular-file named data streams, including Zone.Identifier, in encrypted manifests; full/selective dedicated-folder restoration and resume verification. See `docs/24-named-streams.md`.
- Capture and restore the allowlisted basic Windows attribute mask (read-only, hidden, system, archive, not-content-indexed) with timestamps; exact readback. Legacy metadata stays readable. Isolated VSS lab tests reading a synthetic pre-snapshot file after live mutation. See `docs/23-basic-metadata-vss-alpha.md`.
- Discover eight Windows known folders using the current user Shell API; approve exact local paths and back up a selection as one encrypted generation, with overlap rejection and stale-plan checks. Dedicated recovery is supported; experimental restricted current-user merge added in 0.10.3. See `docs/22-personal-backup-alpha.md`.
- Ordinary Windows file and directory creation/last-write timestamps in authenticated manifests; restore and exact readback in dedicated directories. See `docs/21-timestamps-alpha.md`.
- Persistent shared-reader/exclusive-writer coordination on trusted local storage; explicit authenticated orphan-only permanent cleanup with preview and consent. Do not remove `writer.lock` or use mixed versions. See `docs/20-coordination-cleanup-alpha.md`.
- Reversible keep-latest retirement and reactivation of one selected generation at a time, with authenticated state preview; audit includes retired references and apparent orphan bytes. Retirement itself never deletes chunks; orphan-only cleanup is separate. No automatic repair. See `docs/19-retention-alpha.md`.
- Adaptive Zstandard compression for newly stored chunks; old raw chunks remain readable and deduplicated. MA02 exports require alpha.10 or newer; do not downgrade a repository after writing compressed objects. See `docs/18-compression-alpha.md`.
- Create a password-encrypted repository, optionally with an offline recovery key.
- Capture ordinary files and directories from one selected trusted, quiescent folder, in fixed 4 MiB chunks; each full scan creates a new manifest with deduplicated encrypted content.
- List generation manifests, verify all referenced objects and file digests, restore to a **new** folder only, read back and verify restored contents.
- Export one generation and its referenced encrypted objects to a new `.migra` file; import to a new repository with the original secret. The original repository key and identifier are retained in the exported copy.
- Read-only Win32 uninstall registry and Windows build/profile-registration inventory.
- Desktop forms for those operations, no permanent service; normal build has no broker elevation. No public CLI.
- One-time private invitation, TLS 1.3 peer archive transport with explicit IP and receiver size/path authorization (native execution pending).
- Repository-wide audit of active and retired generations, orphan and pending object counts (no deletion).

- Selective recovery preview, authenticated recovery journal, no-replace per-file publication, resume and verification into a dedicated folder.
- Explicit one-to-one profile SID mapping planner (isolated core contract, not Windows account restoration).

- 27 fixed current-user Windows preferences captured into a standalone encrypted generation; compare with current destination observations; experimental approved restoration of 15 existing numeric values with encrypted checkpoint and best-effort rollback.
- Read-only single-entry Windows attribute, FILETIME, file identity, stream and owner/group/DACL probe; stronger lexical profile-path checks. Windows folder backup preserves bounded supported named data streams and refuses unsupported streams and multi-link files instead of silently losing them; creation and last-write timestamps and basic attribute flags are preserved in source.

- Native read-only current-process token diagnostic and isolated Windows SDK VSS requester and synthetic snapshot-to-repository lab source; no production snapshot-backed capture. The VSS lab is not shipped in the desktop executable.
- Opt-in `broker-lab` feature for same-executable temporary UAC and local IPC diagnostic only; see `docs/16-broker-lab-alpha.md`. No privileged mutation or backup/restore authorization. Normal build rejects the internal mode.

## Earlier milestones

### Alpha.9 application workflows

Back up an application inventory to a separate encrypted generation, export it if needed, and compare on a destination. Registry matches are observations only. The first VS Code adapter captures only explicitly selected settings.json/keybindings.json from a trusted inactive User folder after consent. Restore to a separate review folder; do not automatically apply configuration. See docs/17-app-migration-alpha.md.

### 0.10.0 performance and compatibility

The native synthetic benchmark can be run with `cargo run --release -p migrasoft-core --example repository_benchmark`. Fresh recovery supports a read-only available-space report and checks logical capacity before destination creation. Neither this estimate nor reference timings certify native performance. See `docs/31-performance-compatibility.md`.

## QA evidence

CI jobs are authored, not executed here. See `qa/v0.10.3-validation.txt` for actual evidence and `qa/release-blockers.csv` for the GA gate. Existing earlier QA files are historical, not new execution evidence.
