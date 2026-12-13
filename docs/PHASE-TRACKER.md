# Migrasoft — living development phase tracker

Baseline: 0.10.73 | Updated: 2026-12-13 | Code completion: **INCOMPLETE**

This is the canonical phase-level progress document. Update it in the same change as code, tests, documentation, and release version. Do not infer completion from a version number. Round-one scope is approved; round-two options are working defaults pending explicit confirmation at feature freeze.

## Status definitions

- **Implemented:** the specified source deliverable exists across its defined scope; execution/acceptance evidence is tracked separately. This does not imply GA validation.
- **Partial:** only a subset of the phase or feature is implemented, or only a prototype exists.
- **Not implemented:** no working runtime implementation; design, mocks, and read-only lab scripts alone do not count.
- **Verified:** the exact implementation passed its defined acceptance test in the required environment; no such claim without test evidence.

## Phase matrix

| Phase | Status | Implemented / available | Remaining / acceptance evidence |
|---|---|---|---|
| 0.0.1 Research and requirements | Partial | Scope, research and two planning rounds documented | Setting-level research, name clearance and confirmation of round-two assumptions |
| 0.0.2 Engineering design | Partial | Architecture, threat draft, adapter schema, initial acceptance matrix | Byte-level review, compatibility matrix, design sign-off |
| 0.0.3 Technical feasibility | Partial | Reference vectors, Rust prototype contracts, lab procedures | All P01–P12 native/physical gates; see qa/poc-gates.csv |
| 0.1.0 Core and inventory | Partial | Cargo workspace, Tauri shell, registry application/build/profile inventory; eight current-user Shell known folders; current token SID/profile-root comparison; native IPv4 address table | Native compilation, MSI/MSIX, volumes, other accounts, broader known folders and interface names/types |
| 0.2.0 Peer transport | Partial | TLS 1.3 one-shot archive transfer, private invitation and digest check; Windows local IPv4/best-route preflight, source file sharing restriction and receiver free-space guard | MPA3 bounded resume and receipt recovery plus opt-in local IPv4 discovery added; native resume/lock tests, physical route verification and interface pinning, cancellation, USB4/Thunderbolt/bridge hardware |
| 0.3.0 Snapshot and NTFS | Partial | Basic timestamps and attributes, bounded named streams, ordinary file and directory compression, sparse allocation, complete in-root hard-link groups including compressed or sparse files in ordinary backup and dedicated recovery, metadata preflight, read-only identity/ACL inspection, restricted protected file and tree restore, production coordinated VSS sets and selected component copy backups | Broader ACL/owner fidelity, combined storage/streams and reparse handling, native runtime validation |
| 0.4.0 Repository and incrementals | Partial | Encrypted objects, password/recovery slots, full manifests, fixed chunk dedup, adaptive compressed chunks, audit, reversible retirement and reactivation, shared/exclusive coordination, explicit orphan-only cleanup, MA01 import/MA02 export, authenticated active-generation comparison, consented reconciliation of interrupted publication, and matching-copy repair of referenced chunks and active or retired generation manifests, and ordinary NTFS USN-assisted content reuse | Snapshot-fenced USN integration and scale remain in source scope. Native retention, lock/crash and SMB durability checks remain in validation. |
| 0.5.0 Profiles | Partial | Explicit SID mapping, current-user multi-root personal folder backup, dedicated-folder selective restore and bounded ADS fidelity source; encrypted one-entry and optional tree-wide owner/group/DACL capture and SID mapping review; read-only process token preflight and opt-in UAC diagnostic IPC; token SID/profile-directory and registry file-identity match for current user; restricted protected-file and single-root tree recovery and token primary-group mapping source | Production operation-specific broker authorization, account creation, other-account identity verification, mapping authorization, general ACL application; restricted verified current-user known-folder non-overwrite merge source added, native tests and general profile reconstruction outstanding  Separate disabled-first standard local provisioning script authored; integrated provisioning and native verification still outstanding |
| 0.6.0 Windows settings | Implemented | 281 catalog entries with migration options and destination applicability, 41 capture rules and 29 guarded restore rules, schema 1–3 compatibility, profile-bound encrypted checkpoint and restart recovery. | Native per-build effective behavior, policy, hardware and recovery evidence. |
| 0.7.0 Application migration | Partial | Win32 registry inventory, encrypted inventory comparison, exact-version user-declared dependency planner, hash-bound local MSI capture, native read-only MSI identity inspection, verified staging for manual review, separate hash-bound cache-only Authenticode policy review; explicit interactive single MSI install path with revalidated trust, hash, identity, Cabinet declarations and registration/exit reporting | Native signature and install tests, publisher provenance, automatic package discovery; interactive dependency-driven MSI batch source added, automatic dependency resolution and native execution tests, live adapters and functional verification |
| 0.8.0 Developer adapters | Partial | VS Code two-file capture and typed multi-artifact developer export capture/inspection/staging for WSL, Docker, OVA, database dumps, SQLite, Git, IDEs and toolchains; experimental explicit current-user WSL TAR export and fresh WSL 2 import; bundled SQLite online backup, standalone quick-check and hash | Standalone SQLite verified fresh-file recovery source added; automated trusted local Git bundle/bare mirror source (SHA-1/SHA-256); local Docker image export and restricted untagged load source; Docker volumes/container reconstruction and native load validation, other automated vendor export/import, WSL native test and boot verification, live IDE/toolchain restoration, restricted Hyper-V powered-off export and copy-import source added (native tests pending); general Hyper-V migration, application consistency, native validation and version matrices |
| 0.9.0 Workflow and recovery | Partial | GUI flows, encrypted selective-restore journal, resume, preference checkpoint; multi-generation recovery journal with authenticated per-step receipts, restart inspection and non-destructive abandonment; generation progress and paginated manifest explorer | Alias-safe ordinary verification and strict journal checks added in source; native restart/crash tests, mid-step cancellation, live merge, rollback, full retention UX and complete end-to-end migration |
| 0.10.0 Performance and compatibility | Partial | Size-bounded per-file buffers, indexed exact-component restore selection, fresh restore space preflight, fewer redundant archive reads, native synthetic benchmark harness and CI job | Native benchmark results, memory/throughput/scale targets, Windows build compatibility, filesystem/device matrix |
| 1.0.0-alpha Feature completeness | Partial | Experimental alpha workstreams listed above | All mandatory feature work and traceability |
| 1.0.0-beta Full QA | Partial | Reference tests, Rust/mock-browser tests authored, CI definitions, source-bound automation evidence guard (Python tested), automated axe WCAG 2.1 A/AA checks of every operation tab in light and dark and after each of the 51 mock-browser workflows, deterministic mutation-based robustness tests of the stream-listing, USN, token, IPv4 table, peer offer, security descriptor, Docker archive and Git reference parsers | Native tests, visual baselines, mutation scores beyond the measured stream-listing and USN parsers, manual keyboard and screen-reader review, coverage-guided fuzzing, security review and hardware results |
| 1.0.0-rc.1 Certification | Not implemented | Release criteria documented | Independent review, locked dependencies, SBOM, signing, no critical defects |
| 1.0.0 Code completion | Partial | Source for the feature groups below | Finish all in-scope feature implementations |

## Feature-level tracking

| Feature | Status | Verification / next evidence |
|---|---|---|
| Folder backup, fixed chunk dedup, verify | Implemented | Native tests pending; independent reference only |
| Directory repository and single-generation archive | Implemented | Native round trip, corruption and filesystem durability pending |
| Password and optional recovery key | Implemented | Reference vectors only; native and independent crypto review pending |
| Dedicated-folder selective restore and journal resume | Implemented | Multi-generation orchestration, per-step receipts, restart inspection and bounded manifest explorer source; native crash/concurrency/Windows tests pending; non-destructive abandonment is not general rollback |
| TLS one-shot archive transfer | Implemented | Python TLS reference only; Windows IPv4 inventory and best-route preflight source, receive capacity check and Windows source sharing guard; Rust/physical transport pending |
| Repository audit | Implemented | Covers active and retired references, apparent orphan byte count; native tests pending; no repair or deletion during audit (separate explicit repair/cleanup operations) |
| Registry preference capture and comparison (27) | Implemented | Reference only; native validation pending |
| Selected existing HKCU numeric restoration (15) | Implemented | Exact restore approval, encrypted profile-bound checkpoint published before writes, restart discovery, explicit conditional recovery and readback. Native execution and effective shell-state checks tracked independently. |
| Profile mapping | Implemented | Discover accessible initialized Windows profiles, preview explicit SID and directory pairs from authenticated personal backups, save and reopen approved mappings, and verify the signed-in token, registration and directory identity during merge. New-account provisioning, general ACL application and cross-profile writes remain in the live profile restore group. |
| Filesystem metadata inspection | Implemented | Read-only local entry inspection exposes handle-based identity, hard-link count, timestamps, attributes, streams, owner/group/DACL, and volume filesystem and storage capabilities. Protected entries report unavailable details. Native validation is tracked separately. |
| Privilege broker and IPC | Implemented | Standard desktop uses a typed same-image UAC worker for fixed-volume NTFS journal status and VSS folder snapshots. First-instance local pipe, same-account and same-session PID/token checks, executable identity, fresh challenge, exact-volume native consent and bounded replies are enforced. Account provisioning and filesystem mutation require their own operation integrations. Native UAC acceptance and alternate-account elevation validation remain open. |
| VSS snapshots | Implemented | Desktop performs one coordinated snapshot set across approved fixed NTFS volumes. Explicitly approved eligible standalone copy-backup components require complete directory coverage, verified encrypted objects, successful writer completion and archived VSS metadata. The worker verifies removal before the generation is published. Native Windows provider, writer and crash-cleanup acceptance are tracked separately. |
| Full NTFS preservation | Partial | Creation and last-write timestamps, five basic flags, bounded file streams, ordinary file and directory compression, sparse allocation, named streams alongside a compressed or sparse unnamed stream (`docs/103-named-streams-with-storage.md`), complete in-root hard-link groups including compressed or sparse files in ordinary backup and dedicated full/selective recovery, basic ACL capture and SID mapping preview, restricted protected creation-time file/tree recovery. Remaining work includes general ACL/owner/inheritance application, named streams that are themselves compressed or sparse, external-link handling, native acceptance. |
| Live profile restore and merge | Partial | Restricted current-user known-folder non-overwrite merge source with exact plan, pinned ancestors, matching-content/archived-metadata skip and deterministic conflicts; verified file staging, no-replace handle rename and identity-bound stage cleanup, final planned-output readback; source-provenance requirement and identity-bound consent added; no archived ACL application, other accounts, general rollback or native tests |
| Windows Backup parity | Implemented | Settings coverage is implemented for the approved allowlist and documented manual or provider-specific paths. The desktop reviews 281 catalog entries and destination applicability, captures 41 preferences and restores 29 where supported with encrypted restart recovery. Native Windows 11 settings behavior is tracked separately. |
| Automatic peer discovery / resumption | Implemented | Desktop sender advertisement and receiver discovery on a selected local IPv4 subnet, with private invitation pairing and bounded MPA3 reconnect, verified resume and receipt replay. Native and physical-link runtime checks are tracked separately. |
| Compression / USN-accelerated scans | Implemented | Adaptive chunk compression and ordinary-folder backup with NTFS USN acceleration, authenticated baselines and complete traversal. Reuse requires a journal close record, unbroken continuity and verification under an exclusive file handle. Full scans remain available. VSS-backed journal-only traversal remains open in the repository/incrementals phase. |
| Repository retention, garbage collection, repair | Implemented | Reversible keep-latest retention and reactivation, direct retired export and explicit purge, authenticated orphan-only cleanup, repair of referenced chunks and active or retired manifests using a matching authenticated donor, quarantine of damaged data and interrupted stages, and cleanup of redundant staging names for authenticated publications. Unknown entries are retained. Native lock, crash, filesystem and SMB durability checks remain open. |
| Installer reconstruction and runtime adapters | Partial | Local offline MSI catalog reconstruction is implemented from archived inventory through dependency ordering, trusted digest and cached signature checks, original or explicitly approved newer package selection, interactive execution, and registration verification. Live restore for allowlisted stable VS Code preferences is implemented. Other vendor runtime and application-state adapters remain open. |
| Developer-specific migrations | Partial | VS Code two-file capture and verified restore of allowlisted preferences into missing default-profile files; eleven typed user-created export categories, encrypted multi-file capture, SHA-256 inspection and review-folder recovery source; explicit WSL TAR export and new WSL 2 registration with hash check; SQLite online snapshot source with standalone check and subsequent encrypted capture; Git SHA-1/SHA-256 bundle export and SHA-256 checked new bare mirror source; explicit local Docker image TAR export and restricted single-image untagged load source; restricted powered-off local Hyper-V export and new-ID copy import source; no native vendor execution evidence, other automated adapters, general consistency or boot verification |
| Portable Windows build workflow | Implemented | Source includes the portable build and CI workflow. Native execution and signed distribution are tracked in the validation register. |

### 0.10.22 increment

- Standard local account provisioning companion authored; explicit preview/apply, secure password prompt, disabled-first creation and local group readback. Interactive Windows sign-in initializes the profile. No integrated broker, effective privilege proof, Microsoft account provisioning or native execution. All 25 GA gates remain open. See `docs/53-local-account-provisioning.md`.

## Iteration policy

Bundle work around a feature-group acceptance outcome or shared dependency. Avoid release packaging for intermediate fixes within the same group. Before starting an increment: read this tracker and `qa/release-blockers.csv`, pick highest-value unfinished work, preserve approved scope, and state changed requirement IDs. After work: update version and statuses, actual tests run, skipped/failed tests, new risks, and next actions. Keep historical evidence immutable. `qa/release-blockers.csv` remains the detailed GA risk/evidence register, and `qa/poc-gates.csv` remains the feasibility gate register. Run `python scripts/check-phase-tracker.py` before packaging. Never convert source-only work to verified or declare GA on reference/mock results. No autonomous background work is implied by this policy.

## Versioning policy

Version `1.0.0` means all in-scope product features are implemented in release source. Each feature needs working code through its supported entry points. Partial implementations, placeholders, and lab-only substitutes for required product workflows keep the code version below `1.0.0`. The same source-completion check applies to the `1.0.0` prerelease labels.

Native execution, hardware runs, recorded logs, independent review, signed binaries, and distribution approval go in the validation register. Those items can remain open at `1.0.0`. Build scripts and product security behavior remain in code scope where required. Keep the approved feature scope and publish validation status alongside the code version.

## Latest increment

- 0.10.73 (UI): The desktop interface is rebuilt as a sidebar application that never scrolls the window, with design tokens, a button hierarchy and a session-long repository unlock; dependencies are upgraded and the release pipeline builds a versioned installer with SBOMs. No source feature group changes status. See `PROGRESS.md`.

- 0.10.72 (WIN): Windows Backup settings coverage closes the approved source scope with 281 catalog items, 41 capture rules, 29 conditional restore rules and destination review. Four of 21 source feature groups remain. See `docs/102-windows-settings-coverage.md`.

- 0.10.71 (FS): Standard desktop coordinates multi-volume VSS sets and explicit, coverage-checked writer-component copy backups. VSS snapshot source is implemented. Five of 21 source feature groups remain. See `docs/101-vss-snapshot-sets.md`.

- 0.10.70 (FS): Standard desktop VSS folder backup now spans approval, shadow read, encrypted generation publication and owned snapshot cleanup. Coordinated multi-volume and writer-component backup remain open. See `docs/100-vss-folder-backup.md`.

- 0.10.69 (SEC): Production privilege broker and IPC are complete in source for the approved read-only journal status operation. VSS and other privileged operations still require separate integration. See `docs/99-production-privilege-broker.md`.

- 0.10.68 (APP): The desktop restores supported VS Code editor settings and navigation keybindings into missing files in the signed-in user’s default stable profile. It previews exact values, filters configuration, refuses while VS Code is running, and verifies publication. See `docs/98-vscode-live-preference-restore.md`.

- 0.10.67 (APP): Offline MSI reconstruction is complete in source for the approved local catalog workflow. Explicit upgrade mapping, declared runtime prerequisites and destination registration checks run through the desktop. Vendor runtime and live-state adapters remain open in the broader group. See `docs/97-offline-msi-catalog.md`.

- 0.10.66 (BAK): NTFS incremental folder backup is available through the desktop and repository API. Its authenticated baseline can avoid source data reads under a file-scoped consistency check. The separate VSS-snapshot journal integration remains open. See `docs/96-ntfs-incremental-folders.md`.

- 0.10.65 (USR): Profile mapping is code-complete for initialized Windows profiles. The desktop saves the approved source generation and destination SID/directory pair, then revalidates it in personal merge. Native Windows execution is tracked separately. See `docs/95-approved-profile-mapping.md`.

- 0.10.64 (USR/FS): Ordinary archives and dedicated recovery preserve NTFS directory compression defaults and independently restore each file’s storage state. Completed recovery checks the archived directory default. See `docs/94-directory-compression.md`.

- 0.10.63 (USR/FS): Ordinary backup and dedicated recovery preserve supported compression or sparse allocation on complete hard-link groups. Resume checks both topology and storage layout. See `docs/93-linked-ntfs-storage.md`.

- 0.10.62 (USR/FS, BAK, RES): Ordinary folder capture and dedicated recovery preserve complete hard-link groups. Journaled selective recovery reconstructs and verifies relationships between selected names. See `docs/92-folder-hard-links.md`.

- 0.10.61 (WIN/RES): Windows preference writes save a profile-bound checkpoint with the exact approved values. After interruption, the desktop discovers the checkpoint and explicitly reconciles eligible settings. See `docs/91-preference-checkpoint-recovery.md`.

- 0.10.60 (BAK): Donor-guided active and retired manifest repair and authenticated interrupted-publication reconciliation complete the repository retention, garbage collection and repair code group. See `docs/90-repository-reconciliation.md`.

- 0.10.59: Opt-in local IPv4 sender discovery completes the discovery/resumption code group. Pairing still uses a private invitation. See `docs/89-peer-discovery.md`.

- 0.10.58: MPA3 peer transfers reconnect within a single approved archive session and replay a committed receipt after interruption. See `docs/88-peer-reconnect.md`.

- 0.10.57: Authenticated preview and quarantine now recover interrupted repository staging files and unblock orphan cleanup when the staged files were the only blocker. See `docs/87-interrupted-stages.md`.

- 0.10.56: Flushed, no-replace publication now covers immutable repository files and archive export. VSS synthetic commits inherit the same path. Local filesystem metadata inspection now includes verified volume capabilities and is code-complete. See `docs/86-immutable-publication.md`.

- 0.10.55: Source versioning uses feature completion. Native testing, review, and evidence remain tracked independently.

- 0.10.54 (P02/P03/P05): The broker returns synthetic VSS bytes only after cleanup. The caller validates the frame and reuses its approved writer lease to commit and verify a disposable generation. Native runtime, arbitrary approved-source capture and crash recovery remain open. See `docs/85-vss-caller-commit.md`.

- 0.10.53 (P02/P03): The broker can use its verified requester token on a synthetic VSS shadow. The companion and standalone requester cross-linked for Windows x64; native execution and production publication remain open. See `docs/84-vss-broker-shadow.md`.

- 0.10.52 (P02/P03): On approval, the elevated worker checks live fixture and destination identities under the actual pinned requester’s restricted duplicate. Native execution and reuse of that token on the shadow remain open. See `docs/83-vss-requester-token.md`.

- 0.10.51 (P03): Added limited-token synthetic shadow access and expected refusal scenarios, with paired runtime evidence. Native VSS execution and production client-token binding remain open. See `docs/82-vss-limited-shadow-access.md`.

- 0.10.50 (P02/P03): Combined the pinned transport with caller-side guarded observations in a disposable elevated review. Worker independently checks the frame and displays only the escaped caller claims. Native execution and privileged authorization remain open. See `docs/81-vss-path-bound-review.md`.

- 0.10.49: Refuse the synthetic VSS capture before snapshot creation if writer preparation or identity checks fail. Verify ordered writer checkpoints and cleanup in runtime evidence. See `docs/80-vss-writer-preparation.md`.
- 0.10.48: Fixed duplicate desktop controls and Windows core test compilation. Linux Rust and Chromium QA, Windows-target type-check and dependency locks recorded. Native Windows and production scope remain open. See `docs/79-project-code-qa.md`.
- 0.10.47: The opt-in UAC worker checks the fixed synthetic scope and returns an explicit elevated review result across the pinned pipe. Native execution and binding to real backup operations remain open. See `docs/78-vss-broker-review-lab.md`.
- 0.10.46: Added an opt-in UAC transport lab for bounded challenge and scope echo through the existing peer checks. Production consent and native Windows execution remain open. See `docs/77-vss-broker-transport-lab.md`.
- 0.10.45: Added a fixed, operation-specific local decision frame binding caller, path plan and exact observations. Invalid frames are refused before writer-lock acquisition. IPC, production authorization and native execution remain open. See `docs/76-vss-plan-bound-decision.md`.
- 0.10.44: Added interactive non-elevated Windows review of exact guarded source and repository paths, with default refusal and tests for the approval flow. Native execution and trusted privileged consent remain open. See `docs/75-vss-native-consent-review.md`.
- 0.10.43: The Windows VSS build job is configured to exercise the actual pipe and encrypted timestamp round trip without invoking VSS. Hosted execution and disposable-VM acceptance remain pending. See `docs/74-windows-vss-pipe-smoke.md`.
- 0.10.42: Added a source-bound checker for the sealed VSS build and both disposable runtime cases. Checker tests passed with synthetic fixtures. Native evidence remains pending. See `docs/73-vss-runtime-evidence-check.md`.
- 0.10.41: Carry creation and last-write FILETIME values from both verified shadow files into the synthetic encrypted generation and verify them after restore. Native fidelity evidence remains open. See `docs/72-vss-fixture-timestamps.md`.
- 0.10.40: Move the fixed synthetic VSS payload to a bounded stdin frame with an explicit child handle allowlist. Native execution and authorized production transport remain open. See `docs/71-vss-fixture-pipe.md`.
- 0.10.39: Requester checks the fixed shadow tree and transfers only the two synthetic payloads read from verified handles. The child publishes and verifies the known layout in an isolated encrypted repository. Native execution and production handoff remain open. See `docs/70-vss-byte-handoff.md`.
- 0.10.38: VSS requester checks the resolved path and original NTFS file ID for all four synthetic fixture entries before and after capture. Native execution and shadow descendant authorization remain open. See `docs/69-vss-fixture-descendants.md`.
- 0.10.37: Approval lab checks bounded live descendant list and read access and repeats the source census before and under the repository writer lock. Snapshot-time descendant authorization and native testing remain open. See `docs/68-vss-source-tree-access.md`.
- 0.10.36: Require VSS writer instance and class to match metadata at both status checkpoints and require explicit writer success. Native execution remains pending. See `docs/67-vss-writer-identity.md`.
- 0.10.35: Added opt-in synthetic refusal after snapshot and provenance checks, with a distinct cleanup-confirmed exit code and independent inventory verification. Native execution remains pending. See `docs/66-vss-failure-cleanup.md`.
- 0.10.34: Added elevated disposable-VM VSS repository acceptance runner, separate from the non-elevated build and QA harness. It records binary hashes, process outcome and independent cleanup inventories. Native execution is pending. See `docs/65-vss-native-acceptance.md`.
- 0.10.33: Approval lab acquires the ordinary repository writer lock after checking consent and revalidates approval and repository handles under the lock. Native execution and production publication remain open. See `docs/64-vss-writer-coordination.md`.
- 0.10.32: Approval lab also checks pinned objects and commits directory identities and rights before accepting approval. Native execution and production publication remain open. See `docs/63-vss-publication-directories.md`.
- 0.10.31: Non-elevated approval lab pins the authenticated existing repository header and verifies file identity and digest before consent is consumed. IPC integration and native evidence remain open. See `docs/62-vss-repository-binding.md`.
- 0.10.30: VSS candidate preflight requires destination file and subdirectory creation rights on retained and reopened directory handles. The check leaves the directory untouched. Native acceptance and production repository authorization remain open. See `docs/61-vss-destination-access.md`.
- 0.10.29: Read-only VSS candidate preflight requires source directory-list access on retained and reopened handles; repeats original non-elevated primary token checks and rejects privileged or impersonating callers. Native acceptance and production authorization remain open. See `docs/60-vss-source-access.md`.
- 0.10.28: Read-only UAC diagnostic checks primary token instance, logon session and mutation identifiers during and across observations; tokens on local broker threads cause refusal. Native acceptance and authorized snapshot integration remain open. See `docs/59-broker-token-continuity.md`.
- 0.10.27: Isolated requester checks the single-volume snapshot metadata, canonical device, resolved shadow fixture path and preserved live NTFS file ID before and after capture. Native Windows behavior, broker integration and arbitrary capture remain pending. See `docs/58-vss-fixture-provenance.md`.
- 0.10.26: Retained directory guards with native identity reobservation and test-only local approval composition; privileged execution and snapshot provenance outstanding. See `docs/57-guarded-snapshot-approval.md`.
- 0.10.25: Diagnostic broker pinned process primary-token verification and same-account UAC restriction; native acceptance and operation-specific approval integration remain open. See `docs/56-broker-peer-identity.md`.
- 0.10.24: Test-only snapshot approval contract, caller and exact plan binding, one-use state and expiry. No production authorization or elevated capture. See `docs/55-snapshot-authorization.md`.
- 0.10.23: VSS lifecycle hardening (partial): exact writer census, second writer check after capture, deletion verification for registered snapshots even after partial creation, suspended child job containment. No arbitrary capture, production broker or native acceptance. See `docs/54-vss-lifecycle.md`.

- 0.10.21: restricted protected ACL rights fidelity (partial): ordered full/read/read-execute/modify masks for mapped owner/SYSTEM/Administrators, supported explicit directory propagation, native typed creation validation, exact translated entry preview and approval, local NTFS preflight and readback. General inheritance, deny ACEs, mixed ownership, arbitrary mappings and native tests remain open. See `docs/52-protected-acl-rights.md`.

- 0.10.20: live merge metadata fidelity (partial): exact archived metadata and stream matching for skips, storage capability preflight, verified stage before no-replace handle rename, identity-bound cleanup and final readback. See `docs/51-merge-publication.md`.
- Limits: trusted quiescent current-user profiles only; no general transaction/rollback, hostile writer protection, directory metadata migration, ACL reconstruction, other-account provisioning or native validation. All 25 GA gates remain open.

### Previous increment (0.10.19)

- 0.10.19: advance profile mapping and live personal merge (partial). Encrypted authenticated capture provenance (source SID, profile path, canonical selected folder IDs), guarded root identity preview/recheck, exact manifest root validation, explicit source-to-destination current-user SID mapping at merge. See `docs/50-profile-provenance.md`.
- Limits: no account creation, Microsoft authentication, other-account restore, ACL translation, general rollback, source ownership attestation or VSS fence. Existing generic/legacy captures remain readable for dedicated recovery but cannot enter identity-bound live merge. New personal manifests need 0.10.19+; source and native execution unverified. All 25 GA gates remain open.
- Critical next: production VSS, general ACL/account reconstruction, remaining adapters and native build/test evidence.

### Previous increment (0.10.18)

- 0.10.18: advance FS-011/018, BAK-007, RES-016 and NFR-010 (partial). Bounded ordinary NTFS sparse-file allocation maps in authenticated metadata, zero-hole validation in the logical content pipeline, destination capability check, creation/restoration of sparseness with same-handle zero check and exact interval readback. Existing full, selective and restricted ACL recovery share metadata finish; live merge rejects sparse files. Directory guards retained during capture and path identity rechecked. See `docs/49-ntfs-sparse.md`.
- Limits: up to 4,096 OS-reported allocation intervals per file, subject to existing manifest bounds. No physical-sector equivalence, compressed/sparse directory inheritance, combined compression/sparse/named streams, hard-link preservation, efficient hole-only transfer or general profile merge. Recovery uses dense staging and requires logical capacity; differing allocation granularity or failed sparse operations abort recovery. New sparse manifests require 0.10.18+; prior manifests remain readable. Native compilation and Windows execution unavailable. All 25 GA gates remain open.
- Critical next: execute the exact Windows native QA build and triage failures, finish production VSS/privileged capture, general ACL/account and profile reconstruction, application parity, hard-link preservation and snapshot-fenced USN. No feature freeze or GA without evidence.

### Previous increment (0.10.17)


- 0.10.17: advance FS-018, RES-013/014/016, NFR-010, QA/release evidence (partial): common ordinary output verification checks file identity/link count, exact content, Windows streams and source-compatible attributes; verify directories including empty directories; reject unexpected journal remnants, and verify entire full restore tree before removing completion marker. Strict source-bound Windows lab evidence guard and phase version gate added. See `docs/48-release-readiness.md`.
- Limits: existing quiescent trusted directory restriction remains; not a race-proof privileged restore, no automatic repair of staged hard-link aliases or unknown journal files. Windows build and test execution, actual mutation scores, visual baselines, VSS, USB4 and signing still absent. All 25 GA gates open; no feature freeze.
- Critical next: obtain native build and QA evidence on exact source, triage compile/runtime defects, close production VSS and privileged authorization, general ACL/account reconstruction, application parity and snapshot-fenced USN. Do not treat a reference-test pass as a release-gate pass.

### Previous increment (0.10.16)

- 0.10.16: advance FS-012/018, RES-016 and NFR-010 (partial): authenticate explicit ordinary file compression state, preserve it through dedicated full/selective and restricted ACL restoration paths, validate source/target attributes and verify content after compression changes. Check destination local NTFS compression capability before fresh recovery; completed receipts never authorize compression writes. Windows QA runner collects native build evidence and lockfiles. See `docs/47-ntfs-compression-qa.md`.
- Limits: compressed directories, sparse allocation, hard links and compressed named-stream combinations remain unsupported; no compressed-file live merge; no physical allocation layout or compression-ratio guarantee. Legacy manifests readable; new Windows metadata requires 0.10.16+; no safe downgrade. Native compilation, PowerShell runner execution and Windows verification unexecuted. All GA gates open.
- Critical next: production VSS and authenticated privileged operation boundary, general ACL/inheritance/account reconstruction, remaining application adapters and snapshot-fenced USN integration. Native build and test evidence is a practical prerequisite to safely complete and validate these workstreams.

### Previous increment (0.10.15)

- 0.10.15: advance INV-021, FS-011/012/018, BAK-018/019 and RES-007 (partial): read-only ordinary source metadata scan, bounded counts and issues; reject sparse and NTFS-compressed entries rather than silently lose semantics during tree backup; compare two authenticated active manifests by exact path with bounded pages. Desktop source and acceptance fixtures added. See `docs/46-backup-review.md`.
- Limits: preflight is not a consistency fence, content verification or authorization; root counts conservatively against 20,000 entries, no permissions/manifest byte estimate, no cloud hydration, hard-link/sparse/compression preservation still absent, no USN skipping. No native compilation or Windows validation. All GA gates remain open.
- Next: production VSS and authorization, general ACL/account/profile reconstruction, remaining automated adapters, snapshot-fenced USN integration and native QA.

### Previous increment (0.10.14)

- 0.10.14: advance BAK-013/014, RES-016 (partial). Direct retired MA02 archive export; explicit single retired-manifest purge with all-generation verification, exact repository/commit-state binding, typed full ID, active-generation protection, and orphan-space estimate. No data object removed during purge; fresh separate cleanup approval required. See `docs/45-retired-purge.md`.
- Limits: trusted local repository only, cooperating current-version processes, no secure erasure or guaranteed Windows/SMB durability, no deletion during unresolved manifest recovery. Native tests authored but not run. All GA gates remain open.
- Next: production VSS, broader ACL/account reconstruction, remaining automated adapters and snapshot-fenced USN acceleration; native QA.

### Previous increment (0.10.13)

- 0.10.13: advance APP-013/014/017/020, RES-016 and SEC-024 (partial): local Hyper-V inventory, powered-off GUID-selected export, bounded SHA-256 review of the export tree, explicit digest-approved copy import with fresh VM ID and storage destination, local inventory comparison and post-import disk-path/state checks. Desktop and opt-in native fixtures. See `docs/44-hyperv-migration.md`.
- Limits: trusted offline VM and host, standalone local VHDX, supported export layout, protected quiescent staging, no checkpoints/differencing disks/attached DVD media, no guest boot or network reconstruction, no hostile VMCX parsing or automatic rollback; repository capture is a separate ordinary folder backup. Native compilation and Hyper-V tests not run; all GA gates open.
- Next: production VSS, general ACL/account/profile reconstruction, remaining adapters, USN acceleration and native QA.

### Previous increment (0.10.12)

- 0.10.12: advance APP-014/017/020, RES-016 and SEC-024 (partial): verify approved archive/config and uncompressed layer digests, rebuild a single-image untagged USTAR, retain verified staging handle for local Docker load, reject existing image IDs and check registration plus listed-image changes. Desktop consent and native acceptance fixture authored. See `docs/43-docker-image-recovery.md`.
- Limits: trusted image/CLI/daemon and quiescent private staging required; no generic hostile-layer safety, compressed layers, general archive compatibility, tags/volumes/containers or native execution. Unexpected daemon state requires manual review; no automatic rollback. All GA gates open.
- Next: production VSS, general account/profile/ACL reconstruction, remaining adapters, USN acceleration and native QA.

### Previous increment (0.10.11)

- 0.10.11: advance APP-013/014/017/020 and SEC-024 (partial) with explicit local Docker image export using a full immutable image ID, fixed local Windows named pipe, isolated config, 16 GiB streaming limit, SHA-256 readback and non-overwriting staging; broaden Git object format to uniform SHA-1/SHA-256 refs. Desktop and CI source. See `docs/42-docker-image-export.md` and `qa/v0.10.11-validation.txt`.
- Limits: trusted local Docker daemon/CLI and image, protected quiescent staging required; TAR first-header check only, not semantic image validation. No automatic load, tag/volume/container migration, or Docker runtime tests. Git SHA-256 CLI reference passed, native Rust not run. All GA gates remain open.
- Next: prioritize production VSS, account/profile and ACL reconstruction, remaining automated adapters, USN acceleration and native validation.

### Previous increment (0.10.10)

- 0.10.10: advance APP-013/014/017/020, SEC-024 and RES-016 (partial) with automated trusted local Git bundle export and no-checkout bare mirror recovery, exact ref comparisons, independent SHA-256, bounded vendor output, strict object verification, and desktop integration. See `docs/41-git-migration.md` and `qa/v0.10.10-validation.txt`.
- Limits: committed SHA-1 history and refs only; no uncommitted state, worktree, LFS payloads, submodule repos, linked/shallow/alternate repositories. Trusted installation/input/staging required; vendor code is not sandboxed. No native Rust execution or Windows QA. All 25 GA gates remain open.
- Next: production snapshot authorization/capture, general ACL and account reconstruction, remaining automated adapters and USN acceleration.

### Previous increment (0.10.9)

- 0.10.9: advance P03, FS-017, BAK-001/002 (partial) with handle-based read-only volume identity and snapshot layout preflight, plus bounded multi-page live USN journal observation. Desktop diagnostic, Rust and browser test definitions, independent reference checks, CI. See `docs/40-snapshot-preflight-usn-range.md` and `qa/v0.10.9-validation.txt`.
- Limits: initial candidate requires ordinary local fixed NTFS source and separate local NTFS destination, with distinct GUIDs and serials; not an authorization, provider test or authenticated repository check. USN observation is limited to 128 pages/100,000 scanned records; live fence does not prove snapshot consistency. No snapshot creation or incremental skipping enabled. Native execution remains unavailable; 0/25 GA gates verified.
- Next: operation-specific production snapshot authorization and capture, general ACL/profile reconstruction, automated application adapters, snapshot-fenced USN acceleration and native QA.

### Previous increment (0.10.8)

- 0.10.8: advance FS-005/006, USR-007/008, RES-015/016 (partial) with restricted creation-only protected tree recovery. Entire policy and content preflight, exact authenticated preview, parent/file identity checks, creation-time ACLs, supported basic metadata, final content/ACL and exact child-set verification. Desktop and native acceptance test authored. See `docs/39-private-acl-tree.md` and `qa/v0.10.8-validation.txt`.
- Limits: one root, at most 1,024 entries, common source owner/group, explicit protected directory ACLs of owner and SYSTEM with OICI, only supported full-control allow-only file ACLs, no streams or general inheritance/SACL, no live profile merge, resume or rollback. Trusted quiescent destination only; failure can leave partial private content. Production VSS still restricted to lab. No native QA; 0/25 GA gates verified.
- Next: production VSS operation authorization, broader safe ACL reconstruction, account reconstruction, automated adapters and native QA.


- 0.10.7: advance P03, FS-017, BAK-001 and RES-016 (partial) with a synthetic snapshot-to-repository lab bridge. SDK requester retains transient snapshot while a fixed opt-in Rust child captures two known fixture files, verifies and restores through encrypted repository export/import. Strict shadow-device/fixture path, content and tree checks, snapshot identity and deletion readback, build-only CI. See `docs/38-vss-repository-lab.md` and `qa/v0.10.7-validation.txt`.
- Limits: isolated disposable VM only; no production VSS operation authorization, arbitrary folder or profile capture, multi-volume sets, writer-component success or crash cleanup guarantees. Native compilation/execution remains unverified. All 25 GA gates remain open.
- Next: integrate operation-specific broker and authorized VSS capture; finish ACL tree recovery, profiles, vendor adapters and snapshot-fenced USN; then native QA. No feature freeze yet.

### Previous increment (0.10.6)

- 0.10.6: advance FS-005, FS-006, USR-007/008 and RES-002/007/016 (partial) with authenticated single-file recovery into a new private directory inside the verified current-user profile. Native token primary-group query, explicit owner/group translation preview, creation-time protected security descriptors, pre-write security verification, no-overwrite creation and content/descriptor readback. Desktop flow, native acceptance test and policy reference tests added. See `docs/37-private-acl-recovery.md` and `qa/v0.10.6-validation.txt`.
- Limits: protected full-control allow ACEs for source owner, SYSTEM and Administrators only; no inherited/deny entries, unknown trustees, named streams, existing ACL writes, general account creation or directory-tree ACL reconstruction. Only trusted non-elevated disposable Windows profiles; interrupted recovery can leave a partial private directory. Native compilation/execution remains unverified. All 25 GA gates remain open.
- Next: integrate VSS with authorized broker capture, expand ACL/tree fidelity and general profile restoration, finish vendor adapters and snapshot-fenced USN, then comprehensive native QA. No feature freeze yet.

### Previous increment (0.10.5)

- 0.10.5: advance BAK-012/020 and RES-016 with explicit named active-generation recovery from a matching donor, including missing/damaged referenced objects, authenticated stale-plan protection, preserved quarantine and complete file verification before commit publication. UI workflow and regression tests added. See `docs/36-manifest-recovery.md`, `qa/v0.10.5-validation.txt` and compact continuation state `docs/SESSION-HANDOFF.md`.
- Limits: trusted cooperating local repositories only; exact known ID and usable matching donor required. Recovery may reintroduce a previously removed generation as active after explicit consent. Authenticated target manifests and existing retired targets are refused. Native tests and durability remain unverified; all 25 GA gates remain open.
- Next: operation-specific VSS integration, production ACL application and general profile reconstruction, automated developer adapters, snapshot-fenced USN and native end-to-end QA. Do not declare feature freeze until mandatory requirements are implemented.

### Previous increment (0.10.4)

- 0.10.4: advance BAK-018, FS-005, RES-002/016 and developer SQLite recovery. Native read-only NTFS USN query and bounded V2 page parser/lab; fixed synthetic protected-DACL round-trip test; SHA-256-bound standalone SQLite recovery with fresh-directory staging, quick check, no-overwrite publication and desktop integration. See `docs/35-native-closure.md`, `qa/v0.10.4-validation.txt`.
- Limits: all native Rust/Windows code uncompiled/unexecuted here; no incremental skip, snapshot fence, live ACL writes or VSS capture. SQLite restore requires trusted local parents, source standalone DELETE mode and protected plaintext staging. All 25 GA gates remain unverified.
- Next: operation-specific VSS broker integration, actual restricted ACL application and recovery, general profile reconstruction, automated vendor adapters, snapshot-fenced USN reconciliation, then native QA.

### Previous increment (0.10.3)

- 0.10.3: advance NET-010, BAK-012/020, USR-006/007/012, RES-006/007/008/016, FS-005/006 and APP-008/010/011/016/019. MPA2 explicit fresh-invitation resume, matching-donor chunk repair with quarantine, restricted current-user known-folder merge, mapped basic descriptor serialization, interactive MSI batch execution. See `docs/34-critical-path.md`, `qa/v0.10.3-validation.txt` and `scripts/windows-qa.ps1`.
- Limits: no native Windows or Rust execution; no VSS integration, ACL application, general account/profile reconstruction, automatic dependency discovery, other vendor adapters, USN, full rollback, discovery, hardware validation or signing. MPA2 uses fresh consent, not unattended resume; partials can remain. Merge is disposable-test-profile only and inherits destination permissions; no existing file overwrite or directory metadata restoration. Repair needs matching verified donor; no missing manifest recovery. MSI batch stops on uncertainty and has no persistent batch journal. All 25 GA gates remain unverified.
- Next: integrate VSS and operation-specific broker authorization, native ACL application and secure recovery, broaden profile and developer adapters, validate the actual Rust build and Windows integration, then full QA and release certification. Do not enter 1.0.0-alpha until mandatory functionality is complete.

### Previous increment (0.10.2)

- 0.10.2: close portions of APP-008/010/011/016/019, USR-007/012, NET-014/016/017, BAK-019 and developer SQLite consistency requirements. Add single MSI explicit interactive execution with native preflight and registration checks; online SQLite snapshots using SQLite backup API, token-bound current-user profile identity inspection, native IPv4 inventory and conservative route/capacity/source-file preflight. See `docs/33-completion-workstreams.md` and `qa/v0.10.2-validation.txt`.
- Limits: no native execution or functional application evidence; trusted staging/parent directories only, cached trust is not provenance, no rollback or automatic installer dependency execution; SQLite plaintext output, possible sidecar access, bounded source and no automatic encrypted capture in same operation; token match does not authorize ACL writes or other profiles; best-route observation is not pinning or physical USB4 proof. No new native acceptance gate verified. All earlier unresolved work remains open.
- Next: integrate VSS snapshot capture, ACL application/SID remapping, safe profile merge, other automated adapters, resumable transport, native build and QA. Keep pre-alpha until feature complete.

### Previous increment (0.10.1)

- 0.10.1: close portions of APP-008, APP-015, APP-017 and WSL adapter requirements. Add local hash-bound Authenticode policy review with cache-only chain revocation and exact WinTrust status; separate from staging and execution. Add current-user WSL registration inspection, explicit vendor TAR export and fresh WSL 2 import with hash verification and registration readback. No generic shell, no overwrite, no automated start/stop/unregister. UI, CI reference tests, Rust and mock-browser test definitions added. See `docs/32-native-migration.md` and `qa/v0.10.1-validation.txt`.
- Limits: trust review is not provenance, current revocation evidence, or an enforced installation gate. WSL exports/staged TAR remain plaintext; application consistency, complete distro validation and functional boot unverified. Uses current-user registry as preliminary discovery (not a stable public WSL API). Parent directories must be trusted and quiescent. Vendor failure may leave partial files/registrations. Native compilation and tests not executed. All 25 GA gates unverified; no feature freeze claim.
- Next: VSS-backed capture, ACL writes and verified account mapping, live profile merge, actual trusted installer execution, other vendor adapters, peer resume and native QA. Stay in 0.10.x until mandatory functionality is complete; do not label alpha feature-complete prematurely.

### Previous increment (0.10.0)

- 0.10.0: bounded small-file buffers, indexed selection, non-mutating fresh destination capacity report and pre-write capacity check; authenticate the exact archive object bytes exported, avoid redundant generation reads, permit export of ACL-bearing manifests without enabling restore. Native synthetic round-trip benchmark example and CI job authored. NFR-004/009, RES-012, BAK-019 and archive compatibility remain partial. See `docs/31-performance-compatibility.md` and `qa/v0.10.0-validation.txt`.
- Limits: no measured Rust performance, no storage reservation, logical bytes exclude allocation overhead and journal space; resumed recovery still needs disk checks. Manifest, generation and chunk limits unchanged. Windows and Rust validation unavailable; VSS integration, ACL application, live profile merge, installer execution and automated vendor adapters remain open. All 25 GA gates unverified.
- Next: close mandatory functionality and native validation blockers before claiming 1.0.0-alpha feature completeness. Do not advance solely because of the version number.

### Previous increment (0.9.0)

- 0.9.0: multi-generation review recovery, up to 16 distinct active generations; exact ordered approval, encrypted parent journal, per-generation receipts, completed-child verification, restart inspection, non-destructive abandonment, paginated manifest explorer and desktop progress. CORE-007, RES-007, RES-013, RES-014, RES-016, RES-018 and BAK-009 remain partial across the complete project scope. See `docs/30-recovery-workflow.md` and `qa/v0.9.0-validation.txt`.
- Limits: trusted quiescent local directories only; output is separate review folders, not applied application data/settings/profile merge. No automatic cleanup, full rollback, mid-step cancellation, independent journal rollback resistance or physical validation; a crash before initial journal publication needs manual recovery. Retired generations must be reactivated before resuming. All 25 GA gates unverified.
- Next milestone: 0.10.0 performance and compatibility; prioritize actual native build and tests, remaining VSS/ACL/profile and installer execution gaps, and hardware validation before any feature-complete claim.

### Previous increment (0.8.0)

- 0.8.0: typed developer export bundles (11 categories), exact-path/content approval, bounded streaming encrypted capture, SHA-256 and shallow format checks, verified review-folder staging; GUI and additional Rust/browser test definitions. APP-013, APP-014, APP-017, APP-020, SEC-024, RES-016 remain partial. See `docs/29-developer-exports.md` and `qa/v0.8.0-validation.txt`.
- Limits: user-created exports only, up to eight files and 16 GiB combined; shallow checks do not establish application consistency or safety. No vendor process invocation, automatic imports, Hyper-V multi-file adapter, live profiles, VSS, ACL writes or Windows execution. All 25 GA gates unverified.
- Next milestone: 0.9.0 complete workflows, recovery/rollback and closing existing blockers. Prioritize executable native build and Windows lab evidence before feature freeze.

### Previous increment (0.7.0)

- 0.7.0: exact-version reconstruction plan from source inventory and current destination; bounded user-declared dependencies with cycle and transitive blocker checks; explicit offline MSI collection, expected SHA-256 verification, native read-only product identity comparison and encrypted bundle staging for manual review. APP-003, APP-006–009, APP-016, APP-022–024 remain partial. See `docs/28-installer-milestone.md` and `qa/v0.7.0-validation.txt`.
- Limits: no automatic installer execution, Authenticode trust evaluation, package dependency discovery, signature enforcement, live app data restoration or native testing. MSI metadata is not publisher authentication. The candidate graph reflects declarations, not real dependency discovery. Earlier unfinished phases remain open; all 25 GA gates unverified.
- Next milestone: 0.8.0 developer environment adapters (WSL, IDEs, database-consistent exports, containers and VMs); prioritize executable native tests, live profile/VSS/ACL work, actual application installation and verification before feature completeness.

### Previous increment (0.6.0)

- 0.6.0: expanded settings catalog from 9 to 27 fixed observations and 5 to 15 candidate writable preferences; versioned settings snapshots with legacy reads, canonical REG_SZ restoration and conservative known-policy guard; UI uses backend eligibility. WIN-001, WIN-003, WIN-005, WIN-009, WIN-010, WIN-025, RES-007, RES-015, RES-016 remain partial. See `docs/27-settings-milestone.md` and `qa/v0.6.0-validation.txt`.
- Limits: only existing current-user numeric values; 12 capture-only candidates; incomplete policy detection, registry values not effective settings, non-atomic writes and rollback. Native testing and full Windows Backup catalog mapping pending. All earlier open requirements remain open, including VSS, ACL writes and live profile merge.
- Next milestone: 0.7.0 application reconstruction, verified installer planning, dependency/compatibility checks and consent-based execution; carry forward earlier open gates.

### Previous increment (0.5.2)

- 0.5.2: opt-in tree backup binds basic owner/group/DACL descriptors to every archived entry including the named root; validation rejects partial coverage and malformed descriptors; per-entry SID mapping review. FS-005, FS-006, USR-007, USR-008 remain partial. Full/selective restoration of ACL-bearing generations is blocked before destination creation; ordinary backups unchanged. No ACL writes. See `docs/26-tree-permissions.md` and `qa/v0.5.2-validation.txt`.
- Limits: trusted quiescent local folders, 4 MiB manifest cap, supported basic ACEs only; no SACL, advanced ACEs, destination identity authentication, native compilation or VSS. All 25 GA gates unverified. Old readers reject new field.
- Next: native Windows compilation and integration, authenticated identity verification, safe inheritance/ACL restoration with rollback, VSS and live profile migration.

### Previous increment (0.5.1)

- 0.5.1: standalone encrypted permissions snapshots for one ordinary local file or directory, strict self-relative descriptor parser (basic ordered allow/deny ACEs, owner, group, flags and masks), explicit one-to-one SID review with unresolved identity reporting; desktop capture and preview. FS-005, FS-006, USR-007 and USR-008 (all partial), SEC-024. Native execution remains unverified; no changes to existing folder manifest format.
- Limits: no ACL writes, per-tree ACL capture, native identity authentication, SACL, advanced ACE or effective-access verification. Reference checks are independent, not Rust execution. See `docs/25-permission-preview.md` and `qa/v0.5.1-validation.txt`. All 25 GA gates remain unverified.
- Next: integrate metadata capture for selected trees, bind destination identity, plan safe inheritance and rollback, native Windows build/test, VSS-backed capture and profile restoration.

### Previous increment (0.5.0)

- 0.5.0: roadmap version correction and start of profile/NTFS milestone. Bounded regular-file named `$DATA` streams preserved in authenticated manifests, restored into new dedicated folders, verified on selective resume; old manifests remain readable. FS-007 (partial), FS-020, RES-016, BAK-015.
- Limits: 16 ASCII-safe named streams, 64 KiB aggregate per file, existing 4 MiB manifest cap, no directory streams or full stream allocation semantics. Windows-only restoration; unsupported data fails closed. Native compilation and Windows testing unavailable; no complete profile migration, no VSS integration. All 25 GA gates remain unverified. See `docs/24-named-streams.md` and `qa/v0.5.0-validation.txt`.
- Next: actual Windows build and tests, ACL/SID translation, VSS and live profile migration.

### Previous increment (alpha.15)

- 0.4.0-alpha.15: authenticated basic file/directory attributes, combined handle-based metadata writes, strict allowlist and exact readback; isolated VSS synthetic point-in-time fixture read. FS-003 (partial), FS-017 (lab only), RES-016, BAK-015.
- Limitations: native code uncompiled; no live profile merge, snapshot-backed repository capture, ACL/ADS/link fidelity or native tests. New metadata requires alpha.15+; no mixed versions. See `docs/23-basic-metadata-vss-alpha.md`.
- Evidence: `qa/alpha15-validation.txt`, `qa/alpha15-reference-results.txt`. All 25 GA gates remain unverified; feature counts unchanged (8 implemented, 10 partial, 3 not implemented).
- Next: native Windows build/test, snapshot-backed repository capture under scoped broker authorization, full NTFS fidelity, live profile restoration and application reconstruction.

### Previous increment (alpha.14)

- 0.4.0-alpha.14: current-user Shell known-folder discovery (eight), explicit multi-folder preview bound to canonical paths/repository key, encrypted multi-root capture and pre-commit mapping recheck. FS-001, FS-020, BAK-001, RES-002, USR-006 (partial).
- Limitations: native code uncompiled, current-user only, not a VSS snapshot, no ACL/ADS/link fidelity or live profile merge. Mapped network drives refused for this capture workflow; existing backup limits apply. See `docs/22-personal-backup-alpha.md`.
- Evidence: `qa/alpha14-validation.txt`, `qa/alpha14-reference-results.txt`. All 25 GA gates remain unverified; feature counts unchanged (8 implemented, 10 partial, 3 not implemented).
- Next: native Windows build/test environment, VSS integration, profile/SID and full NTFS fidelity, then application reconstruction and full QA.

### Previous increment (alpha.13)

- 0.4.0-alpha.13: authenticated creation/last-write timestamp metadata for ordinary Windows files and directories; exact readback in dedicated full/selective restores; legacy manifest compatibility; FS-002 (partial), FS-020, RES-016, BAK-015.
- Limitations: no full NTFS fidelity, source-root or access timestamps, VSS, live profile restoration or native verification. Incomplete recovery may reapply approved timestamps; completed recovery is verification-only. New metadata-bearing manifests rejected by old alpha readers; no downgrade or mixed versions. See `docs/21-timestamps-alpha.md`.
- Evidence: `qa/alpha13-validation.txt`, `qa/alpha13-reference-results.txt`. 25 GA gates, none verified. 8 implemented, 10 partial, 3 not implemented feature groups (unweighted).
- Next: establish a Windows build/test environment; implement native VSS capture, ADS/ACL/SID/link preservation and profile merge; installer reconstruction and adapters; USN, repository repair, transport resumption, full QA and release certification. Round-two assumptions remain pending confirmation.
