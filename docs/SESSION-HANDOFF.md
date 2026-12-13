# Migrasoft — compact continuation state

**Baseline:** 0.10.73, code incomplete. **Validation:** 0/25 acceptance items verified. Source package `Migrasoft-v0.10.73-source.zip`. This is a compact state snapshot, not a substitute for the canonical tracker or test evidence.

## Scope and decisions

Apache-2.0, Rust, Tauri v2/React/TypeScript, Windows 11 x64 portable EXE, no cloud/telemetry, optional internet for installers, local/Microsoft account profiles, full/incremental encrypted repositories, direct USB4/Thunderbolt and LAN/Wi-Fi plus external drive storage, hybrid application migration and developer adapters, selective restore/new profiles/merge. Second workshop selections remain working assumptions (not independently approved). Keep the code scope and validation register current. Version 1.0.0 indicates completion of the scoped product code. Testing, review, run logs and distribution approval are tracked independently.

## Current source

Ordinary folder backup now accepts files whose unnamed stream is compressed or sparse and which also have named streams such as Zone.Identifier. Restore applies the layout first, then creates the streams, and checks that they are unchanged. Named streams that are themselves compressed or sparse (for example inherited from a compressed folder) are refused by the scan and by backup with an explicit message. General ACLs, per-stream layouts, live merge and native Windows 11 execution remain open. See `docs/103-named-streams-with-storage.md`.

Windows Backup settings coverage maps 281 catalog items to automatic, capture-only, manual or provider workflows. The desktop reviews applicability on the destination and can compare archived values. The encrypted, profile-bound checkpoint covers 29 writable settings out of 41 capturable settings. Seventeen of 21 source feature groups are implemented. Native Windows 11 effective behavior and policy verification remain independent. See `docs/102-windows-settings-coverage.md`.

The standard desktop now captures approved folders spanning multiple fixed local NTFS volumes in one VSS set. Eligible independent VSS writer components can be explicitly selected for copy backup with verified complete data coverage, writer completion and encrypted metadata preservation. Native VSS runtime acceptance and crash-cleanup evidence remain separate. See `docs/101-vss-snapshot-sets.md`.

The production privilege broker also supports a fixed local NTFS journal status query. Both operations bind the exact selected volume to a local same-image worker. See `docs/99-production-privilege-broker.md`.

The VS Code adapter now has a capture-to-live-restore workflow for allowlisted editor settings and navigation shortcuts. Existing destination files are preserved. Native Windows 11 execution and remaining vendor adapters are tracked separately. See `docs/98-vscode-live-preference-restore.md`.

The desktop now reconstructs applications from approved local MSI catalogs. It matches the archived inventory, prefers exact packages, supports explicit newer replacements on a clean destination, resolves declared MSI prerequisites and verifies registrations after each interactive install. Vendor-specific runtime and application-state adapters remain open, so seven feature groups remain. See `docs/97-offline-msi-catalog.md`.

NTFS incremental folder backup is code-complete for ordinary folders. The desktop and repository API seed baselines and reuse authenticated content with file-level USN proof or perform a normal scan. Fourteen of 21 source feature groups are implemented. VSS-snapshot journal integration and journal-only namespace traversal remain in the scope of the open phases. See `docs/96-ntfs-incremental-folders.md`.

Profile mapping is complete in source for initialized Windows profiles. The desktop saves an authenticated source-generation and destination-account mapping, then revalidates it when the user signs in as the destination and previews a personal merge. Thirteen of 21 feature groups are implemented. Account provisioning and general restore remain in the live profile restore group. See `docs/95-approved-profile-mapping.md`.

Dedicated full and selective recovery preserve captured NTFS directory compression defaults before creating children. File storage is set independently before named streams are restored. Completed selective recovery checks directory defaults without changing them. General ACL fidelity and live merge of compressed directories remain open. See `docs/94-directory-compression.md`.

Ordinary folder capture, portable archives, full recovery and selective recovery now support complete hard-link groups for compressed files or files with a supported sparse allocation map. The new file receives its layout before creating other names, and recovery checks it on readback and resume. General ACLs and combining named streams with compressed or sparse files remain open. See `docs/93-linked-ntfs-storage.md`.

Ordinary folder backups now preserve complete hard-link groups in authenticated manifests and portable archives. Whole-folder and journaled selective recovery restore shared identity for the selected names and verify that no output file links outside the approved tree. Linked ACL capture and broader NTFS fidelity remain open. See `docs/92-folder-hard-links.md`.

Windows numeric preference restoration now commits and verifies a profile-bound checkpoint before writes. Restore / verify can list active checkpoints after restart, compare original, requested and live values and recover eligible settings after fresh approval. Broader Windows Backup parity remains partial. See `docs/91-preference-checkpoint-recovery.md`.

The repository maintenance group is code complete (12 of 21 groups overall). The desktop lists authenticated donor manifests and repairs active or retired backups into the selected location. Interrupted-stage reconciliation can remove a verified redundant publication name while preserving its final file. Native lock, crash, and SMB validation remain open. See `docs/90-repository-reconciliation.md`.

The peer desktop workflow now creates MPA3 invitations with bounded reconnection and receipt replay for the exact approved archive. Existing MPA2 explicit resume remains available in core. Sender advertisement and receiver discovery are implemented. Pairing still requires the private invitation. See `docs/89-peer-discovery.md` and `docs/88-peer-reconnect.md`.

The retention screen now previews and quarantines expected interrupted object and manifest stages under a repository lock and content-bound approval. Quarantine preserves the bytes and supports retry when a matching quarantine copy already exists. Production VSS traversal and broader crash recovery remain open. See `docs/87-interrupted-stages.md`.

Repository object/manifest publication and archive export now share a flushed, no-replace staging path. Windows requests a write-through move. Archive publication leaves an existing destination intact and withholds the final name until payload completion. The local metadata inspector now reports the opened entry’s volume and capabilities, completing the read-only inspection feature. NTFS preservation, production VSS traversal and automatic interruption recovery remain open. See `docs/86-immutable-publication.md`.

The opt-in shadow backup mode now returns a fixed two-file VSS frame after successful cleanup. The caller checks the frame, keeps the approved repository guards and writer lease through the commit, and verifies the result before cleaning up the disposable repository. Native runtime and general authorized shadow traversal and repository crash recovery remain open. See `docs/85-vss-caller-commit.md`.

The opt-in broker shadow lab now uses the same restricted duplicate for approved live-fixture checks and reads from a distinct synthetic tree in a transient VSS shadow on the handle-derived source volume. It reports success only after VSS and fixture cleanup. Native runtime, approved real-source traversal and durable repository publication remain open. See `docs/84-vss-broker-shadow.md`.

The opt-in path review worker now independently reopens the live disposable fixture using a restricted duplicate of the actual pinned requesting process’s primary token. It matches three file identities before returning Yes and restores its original thread context. Native execution and applying the token to VSS shadow handles remain open. See `docs/83-vss-requester-token.md`.

The synthetic VSS requester now has paired allow and deny scenarios that open the actual shadow fixture under a linked limited UAC token. The deny scenario requires refusal at the single protected file before any file content is read. Native execution and production requesting-client token binding remain open. See `docs/82-vss-limited-shadow-access.md`.

The opt-in VSS broker path review displays exact disposable fixture paths scoped to the caller’s live-source census and authenticated destination. Only the non-elevated caller can consume the matching response, revalidate and acquire a temporary writer lock. The elevated worker treats paths as display claims. Native execution, independent caller-scoped shadow observation and production authorization remain open. See `docs/81-vss-path-bound-review.md`.

The synthetic VSS requester now checks writer status after preparation and before snapshot creation. Any exit after starting a snapshot set attempts abort and deletion. The evidence checker validates the ordered writer checkpoints in both lab modes. Windows 11 execution remains open. See `docs/80-vss-writer-preparation.md`.

The QA pass fixes colliding desktop workflow keys and a Windows consent-test compile blocker. It also aligns the Win32 file-open declarations and records the dependency locks used for qualification. Code and native-test gaps are listed separately in `docs/79-project-code-qa.md`.

The isolated Windows broker lab independently checks a fixed synthetic scope and returns an elevated native Yes or No decision bound to the original challenge and scope. Native Windows testing and real operation authorization remain open. See `docs/78-vss-broker-review-lab.md`.

An opt-in Windows UAC transport lab echoes a fixed challenge and scope digest across the pinned named pipe, using a distinct operation and the existing peer identity checks. The echo is diagnostic and Windows execution is pending. See `docs/77-vss-broker-transport-lab.md`.

The VSS approval lab now consumes a fixed decision record bound to its pending challenge, caller, source census and repository identities. It remains process-local. Native execution and privileged acceptance remain open. See `docs/76-vss-plan-bound-decision.md`.

The non-elevated VSS approval lab can display the exact source and repository in a Windows consent dialog. Only an affirmative response can proceed to revalidation and writer-lock acquisition. The prompt is an ignored interactive test. Native and privileged broker acceptance remain open. See `docs/75-vss-native-consent-review.md`.

Windows CI now builds and runs a synthetic smoke test through the actual repository pipe and timestamp restore, without creating a VSS snapshot. This workflow is delivered as source. Hosted and disposable Windows runs remain open. See `docs/74-windows-vss-pipe-smoke.md`.

The VSS evidence checker ties both Windows lab runs to the sealed build source and executable hashes, then checks writer, round-trip, and cleanup evidence. The checker passed synthetic evidence tests. Native VSS execution remains open. See `docs/73-vss-runtime-evidence-check.md`.

The synthetic VSS pipe carries creation and last-write FILETIME values read from the verified shadow file handles. The repository preserves these values in the encrypted generation and checks them after restore. Native execution and production capture remain open. See `docs/72-vss-fixture-timestamps.md`.

The VSS repository lab transfers the two verified synthetic payloads over a bounded anonymous pipe. Only the read end and the two output handles are inherited by the child. Native execution and production capture remain open. See `docs/71-vss-fixture-pipe.md`.

The fixed VSS repository child accepts only the two bounded synthetic payloads read from verified shadow handles. The requester validates tree shape and hands off bytes without a source path. Native execution and production capture remain open. See `docs/70-vss-byte-handoff.md`.

The VSS requester verifies the resolved shadow path and original NTFS file ID for each synthetic fixture directory and file. It retains all four shadow handles until the next writer check. Native execution and production authorization remain open. See `docs/69-vss-fixture-descendants.md`.

The non-elevated VSS approval lab now checks access to a bounded live source tree and rechecks each observed directory and file identity during approval. Native testing and snapshot-time authorization remain open. See `docs/68-vss-source-tree-access.md`.

The VSS requester now checks each status report against both the writer instance and class IDs discovered in metadata, before and after synthetic repository capture. Native execution and production capture remain open. See `docs/67-vss-writer-identity.md`.

The disposable-VM VSS lab can deliberately refuse capture after confirming the synthetic shadow fixture. Acceptance requires explicit cleanup confirmation and unchanged independent inventories. Native verification and production capture remain open. See `docs/66-vss-failure-cleanup.md`.

The disposable Windows VSS repository acceptance runner collects requester logs and executable hashes, checks before-and-after shadow and fixture inventories, and records an explicit pass or failure. Native execution and production capture remain open. See `docs/65-vss-native-acceptance.md`.

The non-elevated VSS approval lab takes the existing repository writer lock only after validating affirmative consent and rechecks the binding and approval expiry with the lock held. Native validation and production capture remain open. See `docs/64-vss-writer-coordination.md`.

The non-elevated VSS approval lab retains the repository objects and commits directories, checks their resolved paths and identities, and reopens both with list and add-file rights before accepting approval. Native validation and production capture remain open. See `docs/63-vss-publication-directories.md`.

The non-elevated VSS approval lab authenticates the destination repository header and binds approval to its retained file identity and exact bytes. Native validation and production capture remain open. See `docs/62-vss-repository-binding.md`.

VSS preflight requires permission to add files and subdirectories at the destination. It checks those rights on existing directory handles, without creating test files or directories. Native validation and repository-specific authorization remain open. See `docs/61-vss-destination-access.md`.

VSS preflight now requires directory-list access on the pinned source and fresh opens of the requested and canonical paths. It brackets directory observations with checks of the original non-elevated primary token. Native ACL fixture validation is pending. See `docs/60-vss-source-access.md`.

The read-only UAC diagnostic binds each endpoint to its observed Windows primary token and checks for token replacement or modification across the handshake. Local threads with impersonation tokens fail the diagnostic. Windows testing and operation-specific consent remain open. See `docs/59-broker-token-continuity.md`.

The isolated VSS requester now binds an opened shadow fixture directory to the expected snapshot device and the live NTFS fixture file ID. It checks the snapshot properties and retained handle again after capture. Windows SDK compilation and execution are pending. See `docs/58-vss-fixture-provenance.md`.

Guarded source and destination directory observations retained across test-only non-elevated approval; no IPC integration or privileged authorization. Native execution outstanding. See `docs/57-guarded-snapshot-approval.md`.

Diagnostic broker now binds pinned process handles to primary token SID/session/elevation and repeats checks; cross-account UAC rejected. No snapshot authorization integration yet. See `docs/56-broker-peer-identity.md`.

Test-only snapshot approval state with exact caller/plan equality, random challenge, monotonic 120-second lifetime and consumption on refusal. Not wired into native broker. See `docs/55-snapshot-authorization.md`.

VSS lab lifecycle hardened: writer census and recheck, partial creation cleanup verification, suspended fixed child assigned to kill-on-close single-process job. Still synthetic-only and uncompiled. See `docs/54-vss-lifecycle.md`.

Local standard account provisioning companion script (administrator operated, disabled-first, explicit approval, Users group SID and direct group readback, interactive Windows sign-in); not integrated and not native tested. See `docs/53-local-account-provisioning.md`.

Protected ACL rights fidelity source: preserve four exact explicit allow masks with owner full control, SYSTEM/Administrators optional, directory propagation flags 0 or 3, common owner/group, authenticated per-entry approval, typed creation-only Win32 checks and readback. Local NTFS and storage preflight required. General inheritance, deny ACEs and arbitrary mappings remain open; no native execution.

Metadata-aware current-user profile merge: existing files skipped only when content, named streams and available archived metadata verify; supported sparse/compressed files staged and verified before same-parent no-replace handle rename; identity-bound cleanup and final output readback. Trusted quiescent lab only, no whole-merge rollback or native verification.

Identity-bound personal backup and live merge source: authenticated source SID/profile path/exact folder selection, source root guards and approval recheck, verified current-user destination and explicit mapping approval; legacy/generic dedicated recovery remains available, live merge blocked for unprovenanced captures. No account creation or credential migration.

Dedicated recovery verifies matching file content and rejects hard-link aliases/unknown journal entries, checks all output directory/file counts and confirms full restore before removing the incomplete marker. Source-bound native evidence tool and strict lab runner mode added; Python tool tests passed, native changes uncompiled.

Bounded ordinary NTFS sparse allocation maps, zero-hole validation, destination sparse support and exact map readback source; directory guards and identity rechecks during capture. Read-only source compatibility scan, ordinary NTFS regular-file compression capture and dedicated recovery source (no compressed/sparse directories or combined storage/stream configurations), exact-path authenticated generation comparison (manifest-only). Repository crypto, adaptive compression/dedup, generation backup/verify/import/export, selective and multi-generation recovery, reader/writer locks, retirement/direct retired export/typed-ID retired-manifest purge followed by separately approved orphan cleanup, donor-based chunk and named active or retired manifest repair. TLS 1.3 explicit invitation and manual verified-prefix resume. Current-user folder capture/limited non-overwrite merge, basic timestamps/attributes/bounded ADS, ACL capture, SID review and restricted creation-only protected single-file and single-root tree recovery (1,024 entries, common owner/group, supported explicit DACLs); limited preference capture/write with checkpoints. MSI inventory, signature review and consent-based interactive install/batch. WSL and SQLite export/import source, explicit trusted local Git SHA-1/SHA-256 bundle export and new bare mirror recovery source, explicit local Docker image TAR export and restricted single-image untagged load source (uncompressed layers, trusted input, local daemon), restricted local powered-off Hyper-V export and digest-checked new-ID copy import source (trusted standalone VHDX, no checkpoints or boot); other developer exports manually staged. Opt-in SDK/Rust synthetic VSS snapshot tree-to-repository round-trip lab source (not production capture). Read-only handle-based snapshot volume candidate preflight and bounded multi-page live USN observation source; neither enables production capture or file skipping. All native execution unverified. See tracker for exact scope and restrictions.

## Highest-priority remaining work

1. Broader safe production NTFS ACL/owner application with verified SID mapping, general account/profile reconstruction, secure merge and rollback, hard-link/general sparse/stream fidelity.
2. Automated application discovery/reconstruction, live state verification, remaining developer adapters (Docker, Hyper-V, Git/toolchains/IDEs/databases), integrated workflows.
3. Snapshot-fenced USN acceleration, native repository durability validation, storage and hardware compatibility, discovery and interface pinning, performance limits and testing.
4. Native VSS provider, writer and cleanup acceptance, build/lint, unit/integration/visual/accessibility/mutation/fuzz and security testing, physical USB4, locked dependencies, SBOM, signed binaries, name clearance. Do not reduce scope to advance version.

## Where to resume

- Read `docs/PHASE-TRACKER.md` and `qa/release-blockers.csv`; inspect actual code before editing. Update both and this handoff per increment; preserve prior QA evidence. `agents/AGENTS.md` defines governance. Latest detailed change: `docs/102-windows-settings-coverage.md`; VSS snapshot sets: `docs/101-vss-snapshot-sets.md`; original folder workflow: `docs/100-vss-folder-backup.md`; production broker: `docs/99-production-privilege-broker.md`; VS Code restore: `docs/98-vscode-live-preference-restore.md`; MSI catalog: `docs/97-offline-msi-catalog.md`; NTFS incrementals: `docs/96-ntfs-incremental-folders.md`; profile mapping: `docs/95-approved-profile-mapping.md`; directory compression: `docs/94-directory-compression.md`; linked storage: `docs/93-linked-ntfs-storage.md`; link groups: `docs/92-folder-hard-links.md`; preferences: `docs/91-preference-checkpoint-recovery.md`; repository reconciliation: `docs/90-repository-reconciliation.md`; discovery: `docs/89-peer-discovery.md`; reconnect: `docs/88-peer-reconnect.md`; interrupted stages: `docs/87-interrupted-stages.md`; immutable publication: `docs/86-immutable-publication.md`; lab caller commit: `docs/85-vss-caller-commit.md`; broker shadow access: `docs/84-vss-broker-shadow.md`; client token verification: `docs/83-vss-requester-token.md`; limited shadow access: `docs/82-vss-limited-shadow-access.md`; broker review: `docs/81-vss-path-bound-review.md`; writer preparation: `docs/80-vss-writer-preparation.md`; project QA: `docs/79-project-code-qa.md`; scope review: `docs/78-vss-broker-review-lab.md`; scope echo: `docs/77-vss-broker-transport-lab.md`; decision frame: `docs/76-vss-plan-bound-decision.md`; native review: `docs/75-vss-native-consent-review.md`; Windows pipe smoke: `docs/74-windows-vss-pipe-smoke.md`; native runtime evidence checker: `docs/73-vss-runtime-evidence-check.md`; fixture timestamps: `docs/72-vss-fixture-timestamps.md`; fixture pipe: `docs/71-vss-fixture-pipe.md`; byte handoff: `docs/70-vss-byte-handoff.md`; shadow fixture descendants: `docs/69-vss-fixture-descendants.md`; live source access: `docs/68-vss-source-tree-access.md`; writer identity census: `docs/67-vss-writer-identity.md`; controlled refusal: `docs/66-vss-failure-cleanup.md`; acceptance runner: `docs/65-vss-native-acceptance.md`; writer coordination: `docs/64-vss-writer-coordination.md`; publication directories: `docs/63-vss-publication-directories.md`; header binding: `docs/62-vss-repository-binding.md`; destination access: `docs/61-vss-destination-access.md`; source list access: `docs/60-vss-source-access.md`; broker token continuity: `docs/59-broker-token-continuity.md`; VSS fixture provenance: `docs/58-vss-fixture-provenance.md`; protected ACLs: `docs/52-protected-acl-rights.md`; prior merge: `docs/51-merge-publication.md`; prior provenance: `docs/50-profile-provenance.md`; prior sparse fidelity: `docs/49-ntfs-sparse.md`; release readiness: `docs/48-release-readiness.md`; prior NTFS change: `docs/47-ntfs-compression-qa.md`; previous review: `docs/46-backup-review.md`; previous retention: `docs/45-retired-purge.md`; prior Hyper-V adapter: `docs/44-hyperv-migration.md`; prior Docker recovery: `docs/43-docker-image-recovery.md`; Docker export: `docs/42-docker-image-export.md`; prior Git adapter: `docs/41-git-migration.md`; snapshot preflight in `docs/40-snapshot-preflight-usn-range.md`; ACL tree details in `docs/39-private-acl-tree.md`; VSS lab details in `docs/38-vss-repository-lab.md`.
- Run `python scripts/check-phase-tracker.py` and reference suites; run actual native tests if toolchain is available. `scripts/release-evidence.py status` reports open validation items and exits successfully when the register is structurally valid. `scripts/windows-qa.ps1` collects source-bound lab evidence, including optional dependency preparation, fresh portable build, artifact hash and lockfiles; run in a disposable non-elevated Windows x64 developer VM; it is not a GA certificate. Linux Rust and Windows cross-target checks ran in this pass. The Windows 11 and Docker runtime labs are still required.
- Keep chat release summaries brief: download, changed functionality, measured QA and blockers. Historical details are in CHANGELOG, tracker, docs and QA evidence; do not repeat them unnecessarily.
