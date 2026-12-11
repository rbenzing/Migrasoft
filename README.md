# Migrasoft 0.10.72 — Feature-completion work (pre-alpha)

**Version policy.** Version `1.0.0` means the scoped product code is complete. The [phase tracker](docs/PHASE-TRACKER.md) records feature completion. The [validation register](qa/release-blockers.csv) records testing, review, and release acceptance independently.
Apache-2.0 | 2026-12-11 | **NOT GA. Test data only. No compiled executable.**

This cumulative source preview advances the feature-completion work without implying completion of earlier transport or Windows-native milestones. It preserves the design and feasibility prototypes from 0.0.2/0.0.3. The round-two requirements are working assumptions, not individually confirmed selections.

**Compact continuation:** `docs/SESSION-HANDOFF.md` contains the current baseline and critical path; historical details remain in the tracker.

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

## Safety and limitations
Use a disposable Windows VM and synthetic files, not actual profile backups. There is no integrated VSS capture, handle-relative Windows path security, full NTFS metadata fidelity, general live application consistency, production crypto review, verified physical peer transport, automatic discovery/unattended resume, general profile reconstruction, full settings restore, general app reconstruction, permanent deletion of retired generations, arbitrary repository repair, or general rollback. The experimental MPA2 resume, matching-copy repair and restricted current-user merge are unverified and not suitable for important data. Source consistency checks are best-effort, not snapshots. A failed backup can leave orphaned encrypted chunks; the persistent `writer.lock` marker must remain in place. Legacy or incomplete markers fail closed; investigate them offline without deleting or bypassing an active lock. Failed restore leaves an incomplete folder; failed import leaves a new unusable folder without a header; failed export can leave a truncated file. Never use these outputs as the only copy of important data. Only use trusted local directories not subject to concurrent or malicious mutation. SMB, USB4 and external drive durability are not validated. For journaled recovery, including plaintext staging and local NTFS restrictions, see `docs/11-journaled-recovery-alpha.md`. For the peer protocol, trust and filesystem constraints see `docs/10-peer-archive-alpha.md`. Refer to `docs/09-local-repository-alpha.md` and `qa/release-blockers.csv`.

## Build on a Windows 11 x64 developer machine
Install stable Rust MSVC, Visual Studio C++ Build Tools + Windows SDK, Node.js 22 and WebView2. The build requires network access for dependencies. From the repository root:

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cd apps/desktop
npm install
npm run build
$env:CARGO_TARGET_DIR = Join-Path $PWD 'src-tauri\target'
npm run tauri -- build --no-bundle
```

Expected **unsigned** executable: `apps/desktop/src-tauri/target/release/migrasoft.exe`. These commands have not been executed in the current environment. The first successful dependency resolution must generate and commit both Cargo lockfiles and package-lock.json, review licenses/advisories, and switch to locked CI builds. Do not bypass Windows security warnings; use a trusted build in a lab. No signing key included.

## Releases
Releases are built by `.github/workflows/release.yml` on standard GitHub-hosted runners. To publish one, set the new version in every manifest and add its `## <version> ` section to `CHANGELOG.md` (`python scripts/check-phase-tracker.py` checks they agree), then push a matching tag:

```powershell
git tag v0.10.72
git push origin v0.10.72
```

The workflow rejects a tag that differs from the workspace version, runs the full validation workflow, builds the NSIS installer `Migrasoft_<version>_x64-setup.exe`, and publishes it with `SHA256SUMS.txt` and the changelog section as release notes. Versions before `1.0.0`, and any with a suffix such as `-rc.1`, are marked as pre-releases. The installer is unsigned.

## QA
```powershell
# from repository root; independent Python reference only
python -m pip install -r tests/requirements.txt
python tests/reference_vectors.py
python tests/repository_reference.py
python tests/peer_reference.py
python tests/recovery_reference.py
python tests/settings_reference.py
python tests/winfs_reference.py
python tests/token_reference.py
python tests/broker_reference.py
python tests/compression_reference.py
python tests/retention_reference.py
python tests/maintenance_reference.py
python tests/timestamps_reference.py
python tests/developer_reference.py
# browser UI tests using mocked native IPC (not Windows E2E)
cd apps/desktop
npx playwright install chromium
npm run test:ui
```
The screenshot harness captures light/dark evidence; after human review, generate and commit reference snapshots using `MIGRASOFT_COMPARE_VISUAL=1` and Playwright's update-snapshots flag, then enable comparison. Do not treat newly generated baselines as passed regression tests. CI jobs are authored, not executed here. See `qa/v0.10.3-validation.txt` for actual evidence and `qa/release-blockers.csv` for the GA gate. Existing earlier QA files are historical, not new execution evidence.

## Suggested disposable-lab sequence
Create a folder with a few test documents, Unicode names, subdirectories and an empty file. Create a new repository outside that folder, back up, edit/add/remove some files, back up again, list and verify both generations, restore each to its own newly created directory, export the newer generation, import to a third new repository, and verify it. Compare restored data to the test fixtures. Run native tests before opening the desktop. See `docs/10-peer-archive-alpha.md` for the two-PC archive transfer plan and `docs/07-windows-lab.md` for broader physical tests.

See LICENSE. Third-party dependencies have their own licenses. Product name/trademark clearance remains outstanding.

### Alpha.9 application workflows
Back up an application inventory to a separate encrypted generation, export it if needed, and compare on a destination. Registry matches are observations only. The first VS Code adapter captures only explicitly selected settings.json/keybindings.json from a trusted inactive User folder after consent. Restore to a separate review folder; do not automatically apply configuration. See docs/17-app-migration-alpha.md.

## 0.10.0 performance and compatibility

The native synthetic benchmark can be run with `cargo run --release -p migrasoft-core --example repository_benchmark`. Fresh recovery supports a read-only available-space report and checks logical capacity before destination creation. Neither this estimate nor reference timings certify native performance. See `docs/31-performance-compatibility.md`.
