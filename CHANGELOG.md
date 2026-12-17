## 1.0.0-rc.3 — Starts on a new PC

- Start on a PC that has never had the Visual C++ Redistributable. Versions since 0.11.0 would not open there, because they needed `MSVCP140.dll`; Migrasoft now carries what it needs inside the program.

## 1.0.0-rc.2 — Faster to USB drives, and a transfer that gets through

- Write a backup to the drive in whole pieces of 8 MiB. A USB stick that took a 3.2 GB backup in seven minutes now takes it in about two, at the stick's own speed.
- Write a backup as one file on NTFS, exFAT and ReFS drives, and as 2 GB parts only on FAT drives, which cannot hold a larger file. Earlier versions read either.
- Read a backup back from the drive itself after writing it, not from what Windows still held in memory, so that the check finds a drive that loses data.
- Let a direct transfer through Windows Firewall when Migrasoft is installed, on any kind of network but only from nearby addresses, and remove the rules when it is uninstalled.
- Accept a new PC whose address is on the same network as the old one, whatever range the network uses, and list every address of the new PC on its screen.
- Try a new PC that does not answer three times before giving up, and say what to check: the code still showing, the same network, and Wi-Fi that keeps its devices apart. Say at once when nothing is waiting at a typed address.

## 1.0.0-rc.1 — First release candidate

- Save a report of a backup on the desktop, as a restore's already is: `Migrasoft backup report.txt` says where the backup went, what was carried, and what was skipped and why.
- Keep a log of what each backup and restore did, in `%LOCALAPPDATA%\org.migrasoft.app\logs\Migrasoft.log`. When a run fails, the screen names it. It holds times, folder names, counts and error messages, and never a password or a transfer code.
- Show the version alone in the title bar. The "pre-release" label is gone.
- Replace "Pre-release. Use test data only." with a plain notice: you use Migrasoft at your own risk, it comes without warranty, and nothing is claimed for it beyond the PCs it was tested on.
- Number this version as the first candidate for 1.0.0: the scoped code is complete, and 1.0.0 follows when it has been checked between real PCs.
- Add a script, `apps/desktop/real-app/app.mjs`, that uses the built program through its own window and compares what comes back, file by file.
- Publish, in a release, the installer that validation built, not a second build.

## 0.11.1 — Settings checked against a real desktop

- Read "Item check boxes" and "Show compressed and encrypted files in color" from the registry values Windows acts on. 0.11.0 read two that Windows does not use, so it never carried the first and carried a leftover value for the second. What a 0.11.0 backup holds for these two is not applied.
- Apply "Folder size in tips" and the color of compressed files on a PC that has never changed them, where they have no value in the registry yet.
- Carry how the desktop picture is fitted to the screen only together with the picture, and list it only then. Without the picture it would have refitted the picture the new PC already has.
- Once the picture from a backup is showing, remove the picture of another kind that an earlier restore saved beside it.
- List an application's registry key once, and do not miss one, when another program changes the registry while the list is being read.
- Name a backup's folder after the date on the PC's own clock. It used the date in UTC, which in the evening in the Americas is already tomorrow's.
- Count the desktop picture among a backup's settings on the restore screen, as the backup screen does.
- Where a carried registry setting names the old profile's folder, make it name the new one, so that an application's recent files and paths still work when the account has another name on the new PC.
- Say, before a restore starts, when a drive it writes to has less room than the backup holds. The restore is not refused: a second run of an interrupted restore needs far less.
- Check the region formats in a backup against what Windows would hold there before applying them, and refuse a backup's settings that do not pass. Settings from 0.11.0 backups are still applied.
- Carry Windows' own copy of the desktop picture when the file the user chose is too large, of another kind, or gone, and list the picture to set by hand when neither can be carried.
- Carry the rest of an application's registry key when one value in it cannot be read, never let the registry settings stop a backup from being made, and say in the result which keys were left out.
- Say what was written when registry settings are put back, not what the backup held; list the settings to check when applying them stops part-way; and say when a backup's settings were saved by a version this one does not read.
- Still a pre-release: it has not been run between two real PCs.

## 0.11.0 — One full backup, in a wizard

- Replace the application with a wizard. Back up: choose user profiles and other folders, applications, and Windows settings, then a drive or another PC. Restore: open the backup, or receive it, and choose what to put back and where.
- Replace the backup engine. A backup is one stream, split into 2 GB parts so FAT32 drives work, compressed, and encrypted when a password is set. There is no limit on the number of files. Backups made by earlier versions cannot be opened.
- Send a backup straight to another PC over a USB transfer cable or the same network, paired with an eight-digit code the new PC shows.
- Carry application data from `AppData` without its caches, and list the applications to install again. Carry the signed-in user's Windows settings and apply the ones that can be applied.
- Read files that are in use from a Windows snapshot when the app has administrator rights, which it asks for only when another user's profile is chosen.
- Count what a backup will carry before it starts, refuse one that will not fit on the drive, and show a percentage while it runs.
- Read a backup back from the drive after writing it and check every file, unless the user skips the check.
- Choose folders in the Windows folder picker, and save a restore's result as a text file on the desktop.
- Carry the settings that chosen applications keep in the user's registry, such as PuTTY's sessions and 7-Zip's options, and put them back with the application data. Windows' own keys are never read or written.
- Carry the desktop picture, the taskbar's alignment and its search and Task View buttons, and the region's date, time, number and currency formats, with the Windows settings. Backups made by 0.10.73 pre-release builds keep their files but their settings are not applied.
- The app's identifier is now `org.migrasoft.app`.
- Remove everything outside that scope: repositories, generations, incremental backup, retention, repair, permission capture, and the installer, developer-export, WSL, Docker, Git and Hyper-V workflows.

## 0.10.73 — Sidebar interface, dependency upgrades and a versioned installer

- Rebuild the desktop interface as a sidebar application that never scrolls the window: one view per task with in-view tabs, a header showing the repository's lock state and the back up or restore direction, and an always-visible status bar. The window defaults to 1280×800 with a 1120×720 minimum. Experimental and laboratory features sit in a collapsed Advanced group.
- Add design tokens for type, spacing, radii and color in light and dark, a button hierarchy (committing actions, previews, destructive actions), and a focus ring that is not the warning color. Retention is split into tabs.
- Keep the repository password in memory for the session, with a Lock button and a 10-minute idle lock, instead of wiping it after every operation. This changes the previous behavior.
- Upgrade the RustCrypto family (aes-gcm, sha2, hkdf, argon2), getrandom, zstd, rusqlite and time. The stored known-answer tests for object encryption and key derivation pass unchanged, so existing repositories stay readable. This fixes RUSTSEC-2026-0459 and RUSTSEC-2026-0009. Upgrade Vite to 8, TypeScript to 7 and Node.js to 26.
- Build a versioned NSIS installer with CycloneDX SBOMs and a checksum file from a release tag, with a manual dry run. CI also runs cargo-deny, accessibility checks in both themes, and boundary tests found by mutation testing of the byte parsers.
- Keep named data streams on compressed and sparse files; refuse compressed or sparse named streams, which the manifest cannot yet describe.

## 0.10.72 — Windows Backup settings coverage

- Review 281 Windows settings and their automatic, manual, provider or policy disposition on the destination.
- Capture 41 preferences and restore up to 29 where supported. Extend the encrypted preference checkpoint to documented Windows input and accessibility APIs.
- Preserve version 1 and 2 settings archive compatibility.

## 0.10.71 — Coordinated VSS snapshot sets

- Capture up to eight approved folders across fixed local NTFS volumes in one VSS set.
- Explicitly approve eligible writer components with full data coverage. Save verified backup and writer XML with the encrypted generation after successful writer completion and snapshot cleanup.
- Preserve standalone single-folder layout and map multiple roots to their labeled restore folders.

## 0.10.70 — VSS folder backup

- Preview and back up a folder on a fixed local NTFS volume from a writer-coordinated Windows shadow copy.
- Capture and verify the folder in its encrypted repository under the normal desktop account. Publish the generation after the elevated worker confirms removal of the snapshot set.
- Reuse the existing generation verify, restore and export paths.

## 0.10.69 — Production privilege broker and IPC

- Read fixed local NTFS journal status through a typed same-executable UAC worker in the standard desktop build.
- Bind requests to the approved volume and a fresh challenge. Verify both process identities and the elevated consent before querying the volume.
- Return structured status or a scoped error over the local pipe. Expire consent if the caller exits or the deadline passes.

## 0.10.68 — Live Visual Studio Code preference restore

- Preview and restore supported editor preferences or navigation shortcuts into a missing file in the default stable VS Code profile.
- Filter archived configuration to an allowlist. Require a closed IDE and approval bound to the destination.
- Preserve existing data and verify the newly created file.

## 0.10.67 — Offline MSI catalog reconstruction

- Match independently reviewed local installers to a captured application inventory.
- Prefer original versions and support explicit newer replacements on a clean destination.
- Resolve declared MSI prerequisites, require exact-plan consent, and verify registration after each interactive install.

## 0.10.66 — NTFS incremental folder backup

- Seed a baseline and reuse authenticated chunks for proven unchanged NTFS files without rereading their source contents.
- Enumerate the complete directory tree on every run and fall back to ordinary reads when journal or file evidence is unavailable.
- Report source reads avoided in the desktop workflow.

## 0.10.65 — Approved Windows profile mappings

- Pair an authenticated personal backup with an explicitly selected initialized Windows profile.
- Save the approved mapping as an encrypted repository generation and reuse it in the personal merge workflow.
- Revalidate the backup manifest, registered destination directory and signed-in account before preview and application.

## 0.10.64 — NTFS directory compression

- Capture compressed directories and restore their compression inheritance setting before creating descendants.
- Apply each file's own storage setting before writing named streams, independently of directory defaults.
- Verify directory compression against the manifest when reopening a completed selective recovery.

## 0.10.63 — Compressed and sparse hard-link recovery

- Capture complete hard-link groups containing compressed files or files with a supported NTFS sparse allocation map.
- Prepare storage on the first restored file before creating additional names and verify the resulting layout during recovery and resume.

## 0.10.62 — Folder hard-link preservation

- Preserve complete hard-link groups when backing up ordinary folders, with authenticated group membership in the generation and portable archive.
- Recreate links among the selected names during dedicated full and journaled selective recovery. Verify content, group identity, and the exact number of output links.
- Show eligible link groups in source and restore previews and report topology differences in generation comparison.

## 0.10.61 — Windows preference checkpoint recovery

- Save the exact approved preference changes and their original values in an encrypted, profile-bound checkpoint before the first write.
- Discover active checkpoints after restart, preview current eligibility and approve recovery of the original values.
- Bind approvals to the authenticated repository, exact plan and profile. Skip conflicting and unavailable values during recovery.

## 0.10.60 — Repository reconciliation

- Recover missing or damaged active and retired generation manifests from an authenticated donor catalog while preserving the selected visibility.
- Preserve separately published data when clearing an authenticated interrupted hard-link staging name.
- Complete the retention, garbage collection and matching-copy repair feature in source.

## 0.10.59 — Local peer discovery

- Discover senders that opt in on the selected local Windows IPv4 interface.
- Display address hints and preserve private invitations, TLS authentication and explicit transfer consent.

## 0.10.58 — Peer transfer reconnection

- Add MPA3 invitations with bounded reconnection to the approved sender, receiver and archive.
- Resume only after validating the retained prefix. Recover a missing receipt within the same session without publishing twice.
- Preserve MPA1/MPA2 sender compatibility and the existing explicit MPA2 preparation API.

## 0.10.57 — Interrupted repository write quarantine

- Preview and quarantine interrupted object and manifest staging files through authenticated desktop commands.
- Bind approval to file identities and hashes, preserve exact copies before clearing staging names, and support a safe retry after a partial quarantine.

## 0.10.56 — Immutable repository publication

- Publish flushed repository objects, manifests, and archive exports without replacing an existing destination.
- Use Windows write-through moves and clean up staging files after handled failures.
- Leave the final archive filename unused until the export completes.
- Complete the read-only filesystem metadata inspector with local volume identity and storage capability reporting.

## 0.10.55 — Source-completion version policy

- Define 1.0.0 by completion of the scoped product code. Report testing and distribution evidence independently.

## 0.10.54 — Caller-owned synthetic VSS commit (pre-alpha)

- Add an opt-in shadow backup mode that returns a fixed, validated synthetic frame after VSS cleanup.
- Commit and verify the generation from the non-elevated caller using its authenticated repository and existing writer lease.
- Preserve the metadata-only review, shadow-access check, and standalone requester.

## 0.10.53 — Broker token on a synthetic VSS shadow (pre-alpha)

- Add an opt-in broker operation that uses the verified requester token for reads from an actual synthetic VSS shadow.
- Derive the snapshot volume from the verified source handle and keep VSS setup and cleanup outside impersonation.
- Build the fixed native companion with the disposable broker lab. Preserve the existing standalone requester and review-only flows.

## 0.10.52 — VSS requester-token binding lab (pre-alpha)

- Reopen the approved disposable fixture under a restricted duplicate of the pinned requesting process’s primary token.
- Verify source and repository identities before returning approval. Drop impersonation before responding and recheck peer token continuity.
- Use a distinct wire operation for the extended path and file-identity frame.

## 0.10.51 — Limited-token access to synthetic VSS data (pre-alpha)

- Exercise read and directory listing checks on a synthetic shadow under a linked limited UAC token.
- Refuse capture before any fixture content is read when Windows denies the protected shadow file.
- Collect and validate paired access outcomes alongside the existing VSS lab evidence.

## 0.10.50 — VSS broker path review lab (pre-alpha)

- Bind the opt-in elevated review to a disposable source census and authenticated repository selected and revalidated by the non-elevated caller.
- Echo the exact bounded path claims, challenge and scope with the review result before revalidating and briefly taking the writer lock.
- Preserve the existing diagnostic and scope-only operations. The path review worker has no snapshot or repository access operation.

## 0.10.49 — VSS writer preparation checks (pre-alpha)

- Check writer state and identity after VSS preparation, before requesting a snapshot.
- Attempt abort and deletion for any unsuccessful or synthetic-only run after starting a snapshot set.
- Require ordered writer checkpoints with the same writer count in the source-bound native lab evidence.

## 0.10.48 — Desktop and Windows compilation QA (pre-alpha)
- The QA pass fixes colliding desktop workflow keys and a Windows consent-test compile blocker. It also aligns the Win32 file-open declarations and records the dependency locks used for qualification.

## 0.10.47 — Elevated synthetic VSS review (pre-alpha)
- The isolated Windows broker lab independently checks a fixed synthetic scope and returns an elevated native Yes or No decision bound to the original challenge and scope.

## 0.10.46 — VSS UAC scope transport lab (pre-alpha)
- An opt-in Windows UAC transport lab echoes a fixed challenge and scope digest across the pinned named pipe, using a distinct operation and the existing peer identity checks.

## 0.10.45 — VSS plan-bound decision frame (pre-alpha)
- The VSS approval lab now consumes a fixed decision record bound to its pending challenge, caller, source census and repository identities.

## 0.10.44 — Native VSS lab consent review (pre-alpha)
- The non-elevated VSS approval lab can display the exact source and repository in a Windows consent dialog. Only an affirmative response can proceed to revalidation and writer-lock acquisition.

## 0.10.43 — Windows repository pipe smoke (pre-alpha)
- Windows CI now builds and runs a synthetic smoke test through the actual repository pipe and timestamp restore, without creating a VSS snapshot.

## 0.10.42 — Source-bound VSS runtime evidence (pre-alpha)
- The VSS evidence checker ties both Windows lab runs to the sealed build source and executable hashes, then checks writer, round-trip, and cleanup evidence.

## 0.10.41 — VSS synthetic timestamp round trip (pre-alpha)
- The synthetic VSS pipe carries creation and last-write FILETIME values read from the verified shadow file handles. The repository preserves these values in the encrypted generation and checks them after restore.

## 0.10.40 — Bounded VSS fixture pipe (pre-alpha)
- The VSS repository lab transfers the two verified synthetic payloads over a bounded anonymous pipe. Only the read end and the two output handles are inherited by the child.

## 0.10.39 — VSS verified-byte repository handoff (pre-alpha)
- The fixed VSS repository child accepts only the two bounded synthetic payloads read from verified shadow handles. The requester validates tree shape and hands off bytes without a source path.

## 0.10.38 — VSS fixture descendant provenance (pre-alpha)
- The VSS requester verifies the resolved shadow path and original NTFS file ID for each synthetic fixture directory and file. It retains all four shadow handles until the next writer check.

## 0.10.37 — VSS source tree access census (pre-alpha)
- The non-elevated VSS approval lab now checks access to a bounded live source tree and rechecks each observed directory and file identity during approval.

## 0.10.36 — VSS writer identity census (pre-alpha)
- The VSS requester now checks each status report against both the writer instance and class IDs discovered in metadata, before and after synthetic repository capture.

## 0.10.35 — VSS failure cleanup acceptance (pre-alpha)
- The disposable-VM VSS lab can deliberately refuse capture after confirming the synthetic shadow fixture. Acceptance requires explicit cleanup confirmation and unchanged independent inventories.

## 0.10.34 — Native VSS acceptance evidence (pre-alpha)
- The disposable Windows VSS repository acceptance runner collects requester logs and executable hashes, checks before-and-after shadow and fixture inventories, and records an explicit pass or failure.

## 0.10.33 — VSS approval writer coordination (pre-alpha)
- The non-elevated VSS approval lab takes the existing repository writer lock only after validating affirmative consent and rechecks the binding and approval expiry with the lock held.

## 0.10.32 — VSS repository directory binding (pre-alpha)
- The non-elevated VSS approval lab retains the repository objects and commits directories, checks their resolved paths and identities, and reopens both with list and add-file rights before accepting approval.

## 0.10.31 — VSS approval repository binding (pre-alpha)
- The non-elevated VSS approval lab authenticates the destination repository header and binds approval to its retained file identity and exact bytes.

## 0.10.30 — VSS destination access preflight (pre-alpha)
- VSS preflight requires permission to add files and subdirectories at the destination. It checks those rights on existing directory handles, without creating test files or directories.

## 0.10.29 — VSS source access preflight (pre-alpha)
- VSS preflight now requires directory-list access on the pinned source and fresh opens of the requested and canonical paths. It brackets directory observations with checks of the original non-elevated primary token.

## 0.10.28 — Broker token continuity (pre-alpha)
- The read-only UAC diagnostic binds each endpoint to its observed Windows primary token and checks for token replacement or modification across the handshake. Local threads with impersonation tokens fail the diagnostic.

## 0.10.27 — VSS fixture provenance (pre-alpha)
- The isolated VSS requester now binds an opened shadow fixture directory to the expected snapshot device and the live NTFS fixture file ID. It checks the snapshot properties and retained handle again after capture. Windows validation pending.

## 0.10.26 — Guarded snapshot approval (pre-alpha)
- Retain source and destination handles through test-only non-elevated approval; recheck pinned and reopened directory identities and volume metadata. Runtime preview uses the same guarded observation. No broker integration or snapshot provenance proof.

## 0.10.25 — Broker peer identity (pre-alpha)
- Diagnostic-only broker checks pinned process primary token SID, session and expected elevation on both ends, repeats checks during handshake and rejects cross-account UAC. No production capture enabled.

## 0.10.24 — Snapshot approval contract (pre-alpha)
- Add test-only operation-specific pending approval state, exact caller and preflight equality, random challenge, monotonic expiry and consumption on refusal. Not wired to broker or capture.

## 0.10.23 — VSS lifecycle hardening (pre-alpha)
- Require exact writer instance census before accepting snapshot and after repository fixture capture; reject duplicate/missing writers. Verify deletion of registered snapshot even after partial creation. Contain fixed lab child in a kill-on-close single-process job before resuming it. Production capture remains blocked.

## 0.10.22 — Local account provisioning companion (pre-alpha)
- Add administrator-operated preview/apply script with new password prompt, disabled-first account creation, Users group SID verification and failure disable attempt. Windows sign-in initializes the profile; existing authenticated merge follows. No integrated broker or Microsoft account provisioning. Native execution pending.

## 0.10.21 — Protected ACL rights fidelity (pre-alpha)
- Preserve ordered explicit allow ACEs for the mapped owner, SYSTEM and Administrators using four supported numeric access masks. Owner full control remains mandatory. Protected directories can preserve object/container propagation or object-only non-owner ACEs.
- Validate typed entries at the Win32 creation boundary, bind all mapped ACEs into the authenticated plan, display exact per-entry rights, and compare the resulting DACL on readback. Require local NTFS and compatible storage before creating a destination.
- General ACL inheritance, deny entries, arbitrary identity mappings and native acceptance remain open. See `docs/52-protected-acl-rights.md`.

## 0.10.20 — Metadata-aware profile merge (pre-alpha)
- Verify archived content, named streams and metadata before skipping an existing file; preserve other conflicts beside deterministic alternate names. Support bounded sparse/compressed files with destination capability checks.
- Stage file bytes, streams and metadata before no-replace handle rename; check stage identity and use identity-bound failure cleanup. Final readback of all planned destinations before reporting completion.
- Independent merge policy checks and manual Win32 acceptance test authored. No general rollback, other-account recovery or native certification. See `docs/51-merge-publication.md`.

## 0.10.19 — Identity-bound personal profile migration (pre-alpha)
- Require an eligible non-elevated Windows profile identity for personal-folder capture; bind approved account SID, profile location, selected roots and directory identities to the capture preview, hold root guards, and recheck before committing.
- Persist authenticated source SID, profile path and exact canonical folder selection in encrypted personal manifests. Validate root membership and reject malformed provenance; preserve legacy decoding and dedicated recovery.
- Require provenance for restricted live merge and explicitly display source/destination account mapping. Bind both identities to the authenticated merge approval. Generic or older captures cannot be live-merged; dedicated recovery remains available.
- Add native archive/manifest tests, independent provenance policy checks and desktop mock assertions. No native execution or GA certification. See `docs/50-profile-provenance.md`.

## 0.10.18 — Sparse file fidelity and source identity (pre-alpha)
- Preserve bounded NTFS ordinary sparse-file allocation intervals alongside existing encrypted logical content. Validate zero holes on capture, verification, import, export and restore; reject invalid/noncanonical maps, combined sparse/compressed entries and sparse named streams. Require compatible local NTFS destination and exact OS-reported interval readback. Dense staging still requires logical capacity; no general sparse live merge.
- Keep Windows directory guards through recursive capture and recheck file/directory identity and stream observations. This narrows source replacement races, not a full VSS consistency fence.
- Add native sparse full/selective/archive round-trip and nonzero-hole rejection tests, portable range tests, six independent reference checks, and updated CI. All native tests remain unexecuted.
- Maintain GA block: production VSS, general ACL/account migration, hard links, broader Windows/application parity, USN acceleration and native validation remain outstanding. See `docs/49-ntfs-sparse.md`.

## 0.10.17 — Restore verification and release readiness (pre-alpha)
- Reject independently unexpected file aliases, unsupported directory streams, changed file identities and incomplete trees before accepting dedicated restore completion; share ordinary file verification across restore paths. Strict journal names, bounded pending counts and non-destructive rejection of unknown remnants. Existing valid pending files remain reported, not deleted.
- Add source and dependency fingerprinting, native evidence consistency checks, portable binary hash comparison, Windows edition/build recording and strict automation-evidence mode. Block premature 1.0 versioning in phase guard. These checks are not attestation or release certification.
- 199 independent reference tests and 10 actual evidence-tool tests passed; 278 Rust test functions authored; native compilation and all 25 GA gates remain unverified. See `docs/48-release-readiness.md`.

## 0.10.16 — Ordinary NTFS file compression fidelity and native QA handoff (pre-alpha)
- Preserve explicit compression state in authenticated file metadata; native Win32 compression/decompression for regular files without named streams, reparse points, sparse allocation or hard-link aliases. Read back identity, state and content before recovery completion.
- Reject compressed directory inheritance and sparse files; reject compression changes on completed receipts and compressed-file live merges. Check destination volume capabilities before recovery of compressed files. Legacy metadata remains readable; older builds do not understand new compression metadata.
- Expand non-elevated Windows QA runner with optional frontend dependency preparation and VSS lab compilation, fresh portable binary build, lockfile capture and SHA-256 artifact evidence. Do not run elevated or live migration from this harness.
- 199 independent reference tests passed; 275 Rust tests authored; native tests and all GA gates remain unverified. See `docs/47-ntfs-compression-qa.md`.

## 0.10.15 — Backup compatibility and generation review (pre-alpha)
- Add read-only bounded ordinary source metadata scan with explicit blockers, limited issue display, logical byte and chunk estimates, and no snapshot/authorization claim.
- Reject sparse/NTFS-compressed entries in ordinary tree capture rather than silently dropping storage semantics. Existing archives are unchanged; preservation remains outstanding.
- Compare two authenticated active manifests under shared lock, with exact-path add/remove/type/content/metadata-only classifications, bounded pages and no file-object audit claim.
- Add desktop review interfaces, native tests authored, independent policy fixtures and CI. Native compilation and all GA gates remain unverified.

## 0.10.14 — Retired-generation export and purge (pre-alpha)
- Export a retired generation directly without reactivation.
- Preview a permanent purge of a single retired manifest, verify all active and retired generations, bind approval to repository path and exact commit state, require the full generation ID, and exclude active generations. Leave all chunks untouched until separately approved orphan cleanup.
- Desktop integration, native test definitions and independent policy fixtures. Native durability, build and Windows validation remain open.

## 0.10.13 — Restricted Hyper-V migration (pre-alpha)
- Add local powered-off VM discovery, explicit GUID-selected export, and copy import with a new VM ID via fixed inbox Windows PowerShell commands. No remote commands, automatic elevation, startup, deletion or rollback.
- Bound and hash the supported export tree, reject unsupported file layouts, checkpoints, linked files and named streams, require independently reviewed digest before import, and compare local VM inventories. Verify imported disk paths and powered-off registration; no guest functional verification.
- Add desktop review and consent, independent digest/policy fixtures and opt-in native Hyper-V acceptance tests. Native Rust, Hyper-V and GA gates remain unverified.

## 0.10.12 — Restricted Docker image recovery (pre-alpha)
- Validate independently reviewed Docker archive and image configuration digests, uncompressed layer digests and bounded outer USTAR records; generate a new single-image archive with no tags or OCI index.
- Load through the fixed local Windows Engine pipe from a verified retained file handle, reject existing image IDs, verify registration and compare listed images/tags. Add desktop consent workflow and acceptance fixtures.
- Trusted archive/daemon and protected staging only; no native Rust or Docker execution, container/volume recovery or GA certification.

## 0.10.11 — Docker image export and Git object-format support (pre-alpha)
- Add explicitly approved local Docker image export via a fixed Windows named pipe, full image ID checks before/after save, bounded streaming, new staging directory, SHA-256 readback and non-overwriting publication. Existing developer export capture can encrypt the TAR; no Docker load or container execution.
- Accept uniformly SHA-1 or SHA-256 Git object IDs, reject mixed widths, add modern Git vendor round-trip fixture and independent tests. Desktop and CI integration; native execution remains unverified.

## 0.10.10 — Automated Git migration (pre-alpha)
- Add explicit non-elevated Git bundle export and restore into a new bare mirror, bounded command output, exact SHA-1 reference comparisons, SHA-256 integrity checks, strict Git fsck, and no checkout or remote retention.
- Integrate desktop workflows and existing encrypted developer artifact format. Add Rust tests and an opt-in vendor round-trip acceptance test, independent real-Git reference tests, and CI coverage.
- Requires trusted Git, trusted quiescent local repositories and staging; excludes uncommitted state, LFS and submodule contents, SHA-256 repositories, linked/shallow/alternate-object repositories. Native compilation and Windows QA remain outstanding.

## 0.10.9 — Snapshot preflight and USN observation (pre-alpha)
- Add read-only native handle-based volume GUID/path, serial, filesystem and drive type observations, repeated directory identity checks, and initial separate-NTFS-volume candidate policy. Expose a desktop diagnostic, not a snapshot operation.
- Add bounded multi-page USN observation with strict cursor/record ordering, upper fence filtering, retained-history and journal-ID rechecks. Extend the lab probe; no snapshot fence or backup skipping.
- Add 13 Rust test definitions, one mock browser test, six passing independent reference checks, and native acceptance procedures. All native execution and GA verification remain outstanding.

## 0.10.8 — Restricted protected-tree recovery (pre-alpha)
- Extend the protected-file recovery boundary to a single permission-bearing tree with at most 1,024 entries, a common source owner/group, explicit private directory DACLs, and supported allow-only file DACLs.
- Validate all descriptors and authenticate all contents before destination creation; bind approval to the entire manifest, mapped trustees, verified current user/group, destination and parent identity. Create new private objects only, verify identities, ACLs, contents and exact child sets. Restore supported metadata after descendants.
- Add desktop preview/approval, native disposable-profile acceptance test, independent policy reference tests and CI. No general ACL application, SACL, live merge, rollback or resume. No native execution or GA verification.

## 0.10.7 — VSS repository acceptance bridge (pre-alpha)
- Expand isolated VSS requester to a two-file tree with post-snapshot live mutation and new-file exclusion; check snapshot identity, state and cleanup.
- Add opt-in Rust synthetic shadow-device capture using the existing repository walker, manifest/content verification, encrypted archive export/import and dedicated-folder restore acceptance harness.
- Add exact fixture path/content gates, bounded fixed child execution, build-only Windows CI, independent reference tests and manual lab procedure. No production broker or arbitrary snapshot capture. All native tests and GA gates remain open.

## 0.10.6 — Restricted protected-file recovery (pre-alpha)
- Query actual Windows token primary group; map the archived owner and eligible primary group to the verified non-elevated current identity.
- Authenticate an exact single-file plan, create a private directory and protected file with Win32 security attributes at creation, verify descriptors before writing data and verify content/security afterward. No existing ACL or file overwrite.
- Add desktop workflow, acceptance test and reference policy checks. Reject inherited/deny/partial ACEs, unsupported trustees and named streams. General profile/ACL reconstruction and native QA remain open.
- Fix stale visible version and enforce consistency in the tracker check.

## 0.10.5 — Authenticated named-generation recovery (pre-alpha)
- Recover a missing or unauthentic named active manifest and damaged/missing referenced chunks from a separately unlocked matching donor.
- Bind approval to generation ID, repository paths, donor ciphertext and damaged target ciphertext; preserve damaged originals in quarantine. Do not replace authenticated manifests, promote retired targets, or publish until restored contents verify.
- Add desktop preview/approval workflow, Rust and mock UI test definitions, independent reference tests, compact session handoff and updated QA gates. Native validation remains outstanding.

## 0.10.4 — Native feasibility and database recovery (pre-alpha)
- Add bounded read-only NTFS journal query/read and strict V2 layout parsing; lab example emits counts only, never alters journal or skips backup content.
- Add Windows-only protected-DACL round-trip test on a newly created synthetic file. No general ACL application or live profile writes.
- Restore trusted standalone SQLite snapshots with explicit approval, independent SHA-256, read-only quick check, no-overwrite publication and final verification; desktop integration.
- Extend reference tests, native validation instructions and phase/release evidence. No GA gate closed.

## 0.10.3 — Critical-path completion increment (pre-alpha)

- Add MPA2 explicit retry with fresh invitation, digest-bound retained archive prefix, sender prefix verification, exclusive destination coordination and full readback before no-replace publication.
- Add missing/corrupt referenced-object repair from a matching unlocked backup copy, stale-plan protection, preserved quarantine and active/retired generation verification.
- Add restricted non-elevated current-user known-folder merge with exact plan approval, ancestor guards, matching-content skip and deterministic preserve-both conflict names. No overwrite or ACL mutation.
- Reconstruct mapped self-relative basic security descriptors for read-only review; no ACL application.
- Add dependency-ordered interactive MSI batch with preflight of every selected package, exact approval, per-launch validation and stop-on-uncertainty.
- Add independent reference, Rust and mock UI test definitions and Windows QA evidence runner. Feature freeze and all 25 GA gates remain blocked.

## 0.10.2 — Multi-workstream feature-completion increment (pre-alpha)

- Add explicit interactive installation of independently reviewed local MSI files, fixed system `msiexec` invocation, exact package/hash/cached trust validation, conservative embedded Cabinet declaration gate, visible product conflict check, and post-install version/exit-state reporting. No unattended or archive-driven execution, automatic retries, or rollback.
- Add native SQLite online snapshot adapter (bundled rusqlite), bounded page batches and retry window, standalone journal-mode finalization, quick-check and SHA-256; encrypted capture remains a subsequent developer-export operation.
- Add token-bound current Windows user/profile directory inspection and native directory identity matching against ProfileList; no account or ACL writes.
- Add Windows IPv4 address inventory and selected-address/best-route preflight, source file sharing restriction and receiver capacity check; no physical route pinning or resume.
- Add native and mocked UI test definitions, independent reference tests and acceptance procedures. All earlier open gates remain open; no feature freeze or GA certification.

## 0.10.1 — Feature-completion work (pre-alpha)

- Add local MSI hash-bound WinVerifyTrust policy review with cache-only revocation, exact status, retained file handle and explicit state cleanup. No execution or publisher provenance claim.
- Add explicit current-user WSL TAR export and import as new WSL 2 registration via the fixed system executable; require local new directory, restricted name, approval and import hash verification; report incomplete operations without deleting them.
- Add desktop workflows, policy fixtures, native test definitions and manual Windows acceptance procedures. Keep feature freeze and all GA gates blocked.

## 0.10.0 — Performance and compatibility milestone

- Bound backup buffer allocation by actual file length; index exact-component restore selections.
- Add fresh restore capacity preview and pre-write space checks.
- Authenticate exact archive bytes exported, avoid duplicate manifest reads, allow encrypted ACL-bearing archive export without granting restore.
- Add native round-trip benchmark example and CI evidence job, reference scalability fixtures and regression tests.
- Keep all open feature and GA validation gates; no feature-complete or GA claim.

## 0.9.0 — Recovery workflow milestone

- Add authenticated multi-generation recovery with up to 16 distinct generations, separate output folders, source verification before initialization, explicit approval and one generation per step.
- Add restart inspection, independently authenticated step receipts, read-only re-verification of completed children, interrupted child reconciliation and non-destructive abandonment. No live-system rollback or mid-step cancellation.
- Add bounded manifest explorer (200 entries per page) and desktop recovery workflow, progress, and retained staging-file warnings.
- Extend native and mocked-browser test definitions and independent reference fixtures; maintain roadmap and all prior unresolved release gates.

## 0.8.0 — Developer environment migration milestone

- Add eleven typed export categories, multi-artifact encrypted capture and SHA-256 review with repository/path-bound approval.
- Verify typed records, shallow headers and complete content; stage into a new non-overwriting review directory. No shell execution or automatic imports.
- Integrate desktop preview, consent, backup, inspection and staging; add Rust and browser test definitions and independent Git/SQLite fixtures.
- Preserve prior outstanding milestones. Vendor-side export/import automation and application-consistent backup remain incomplete.

## 0.7.0 — Application migration development milestone

- Add exact-version dependency planning with fail-closed conflict, incomplete inventory, cycle and missing-dependency checks.
- Capture selected local MSI packages with independent SHA-256, native read-only ProductCode/ProductVersion/ProductName/Manufacturer matching, encrypted streaming storage and preserved supported named streams.
- Verify and stage installer bundles into new folders for manual review; no automatic execution, signature validation or claim of successful installation.
- Integrate desktop workflows, reference tests, native test definitions and updated phase tracker. Earlier unresolved milestones remain open.

## 0.6.0 — Windows settings development milestone

- Expand fixed settings catalog from 9 to 27 capture rules; 15 candidate writable rules (existing numeric values only).
- Read legacy schema v1 and current v2; preserve separate authenticated generation filenames and reject schema/name mismatch.
- Add canonical decimal-string writes with exact readback, conservative policy guard, and backend-driven UI eligibility.
- Add catalog/encoding, mixed-schema and archive round-trip test definitions; preserve every outstanding 0.5.x requirement.
- Minor-version-sized development sessions; patch releases for fixes/follow-up. Native validation remains pending.

## 0.5.2 — Integrated experimental permission capture

- Opt-in tree generation with authenticated basic security descriptors, including named root, strict all-or-none validation, identity/descriptor recheck and per-entry SID mapping preview.
- Reject full and selective restoration of permission-bearing generations before destination creation; no ACL writes or implicit downgrade. Legacy manifests remain readable.
- Update desktop, acceptance tests and phase tracker. Native tests not executed.

## 0.5.1 — Encrypted permission snapshots and SID review

- Capture one ordinary entry’s owner/group/DACL through a read-only native handle, store a bounded encrypted snapshot, and export/import using the existing repository.
- Parse basic allow/deny ACEs, preserve order and masks, flag inherited entries and unresolved principals, require explicit one-to-one account SID mapping for the preview. No ACL writes or account creation.
- Add desktop capture and read-only mapping UI, regression definitions and reference tests. Repair CI omission of the named-stream reference suite. Native execution remains pending.

## 0.5.0 — Profile and NTFS milestone begins

- Resume roadmap-based versioning; previous milestones and unverified gates stay open.
- Preserve bounded named file data streams in encrypted manifests, restore and verify in dedicated directories; reject unsupported streams.
- Extend native test definitions and version-consistency guard. No native compilation or certification.

## 0.4.0-alpha.15 — Basic Windows attributes and snapshot read lab

- Authenticate allowlisted basic Windows attributes with timestamps; handle-based write and readback in full and selective new-directory restoration. Legacy manifests and journal hashes remain readable; older versions must not open new manifests.
- Extend isolated VSS requester to compare synthetic live and snapshot content after mutation, with no persistent exposure or BackupComplete.
- Author native round-trip and reference tests; update phase tracker. No native execution or GA certification.

## 0.4.0-alpha.14 — Current-user personal folder backup

- Native Shell known-folder discovery; eight allowlisted current-user folders, including local redirection. Explicitly report unavailable locations.
- Encrypted multi-root backup with stable directory labels, repository-bound approval and source mapping recheck before commit. Reject overlaps, reparse/offline/unsupported source metadata using existing restrictions; no partial generation on failure.
- Desktop selection, preview and authorization; existing full/selective new-folder restoration. No live profile merge.
- Native tests authored; independent planning contract tests executed; phase tracker and GA evidence updated.

## 0.4.0-alpha.13 — Ordinary Windows timestamps

- Optional authenticated creation and last-write FILETIME metadata for ordinary Windows files and directories; legacy manifest entries remain readable.
- Apply and read back exact timestamps in full/selective dedicated-folder restoration; completed resume verifies without rewriting.
- Windows native test authored for archive roundtrip, directory ordering, and modified metadata rejection. Independent contract tests added. No native execution or GA claim.
- Living tracker and release gate evidence updated.

## 0.4.0-alpha.12 — Repository coordination and orphan cleanup

- Persistent OS file-lock marker; shared read guards for list, verify, export and restore, exclusive guards for commits and cleanup. No lock unlink on release; old writers fail closed; mixed versions unsupported.
- Explicit, authenticated orphan-only cleanup; authenticate all active and retired commits and files; bind preview to repository path, exact commits and exact orphan blobs; refuse pending or unknown entries. Never delete a generation or referenced content.
- Desktop preview, explicit consent, native test definitions and independent Linux reference checks. No Windows native execution or GA claim.
- Phase tracker and release gates updated.

## 0.4.0-alpha.11 — Reversible retention

- Keep-latest preview and explicit single-generation retirement/reactivation, bound to authenticated commit state. No permanent deletion or automatic retention scheduling.
- Repository audit now verifies both active and retired generations and reports apparent orphan bytes without removing anything.
- Desktop retention controls, native test definitions and independent reference tests. Native and Windows execution remain unverified.
- Living phase tracker and GA gate register updated.

## 0.4.0-alpha.10 — Adaptive compression

- Adaptive Zstandard compression, authenticated MPC1 objects, raw fallback, strict decompression bounds and existing deduplication identities.
- MA02 exports, MA01 raw import compatibility, peer transfer recognizes both archive versions. No downgrade support for mixed repositories.
- Added independent compression reference suite and native unit/integration definitions. No native compilation or GA claim.
- Updated living tracker and release gates.

## 0.4.0-alpha.9 — application migration foundation

- Encrypted versioned application inventory capture and conservative registry comparison.
- Explicit VS Code settings/keybindings capture; isolated-folder recovery only.
- GA readiness audit, tracker and release gates updated.
- No native build, installer execution or live IDE restoration certified.

## 0.4.0-alpha.8 — 2026-12-08

- Add opt-in, same-executable temporary UAC worker for one fixed read-only diagnostic; local restricted named pipe, PID/session checks, limited client access, bounded exchange and child exit verification.
- Add desktop lab consent workflow; normal build rejects internal worker mode. No privileged migration operations enabled.
- Add Windows lab instructions, four independent reference tests, native and mock-browser test definitions, compile-only feature CI step and updated phase tracker.
- Native compilation, UAC, pipe security, VSS and physical tests remain unverified; GA blocked.

## 0.4.0-alpha.7 — 2026-12-08

- Native read-only process token diagnostics and desktop preflight.
- Isolated Windows SDK writer-aware VSS requester lab source; aborts without backup completion; no production integration.
- Token reference fixtures, native test definitions, Windows build-only CI and phase tracker updates.
- No native compilation, snapshot or hardware validation claimed; GA blocked.

## 0.4.0-alpha.6 — 2026-12-08

- Add isolated native Win32 read-only handle inspection, bounded stream enumeration, file identity/link count and owner/group/DACL SDDL inspection.
- Reject unsupported alternate data streams and multiple hard links in Windows folder capture; deny write/delete sharing while reading files. Existing format unchanged.
- Expand metadata UI, native test definitions and independent parser reference checks. No VSS, ACL restoration or privilege broker.
- Update living phase tracker and GA blockers; native execution remains unverified.

## 0.4.0-alpha.5 — 2026-12-08

- Add canonical phase and feature tracker, packaging check and mandatory agent update policy.
- Add selected existing HKCU DWORD preference restoration with exact preview, verified encrypted checkpoint, readback and best-effort compensation.
- Connect UI and author mock store / browser tests. No elevation or full profile restore. Native and physical QA outstanding.

## 0.4.0-alpha.4 — 2026-12-08

- Capture nine fixed HKCU preference observations into encrypted single-file generations with no plaintext staging.
- Compare authenticated snapshots with destination HKCU values; no registry writes.
- Add native single-entry file attribute and FILETIME inspection, stronger profile path validation and native/GUI test definitions.
- GA remains blocked; no native compilation or hardware validation.

# 0.4.0-alpha.3 — 2026-12-08
- Add selective generation recovery preview and plan binding, encrypted restore journal and receipt, per-file verified no-replace publication, resume validation and cooperative destination locking.
- Add desktop selective recovery workflow with explicit approval and root listing; preserve old full-folder path as legacy preview.
- Add explicit one-to-one registered profile SID mapping contract. No account creation or ACL mutation.
- Add eight native tests, one mocked browser workflow and six independent recovery reference checks. Native compilation remains outstanding.
- Preserve existing repository and archive formats. GA remains blocked.

# 0.4.0-alpha.2 — 2026-12-08
- Add MPA1 one-shot encrypted archive transfer source with TLS 1.3 invitation certificate trust, one-time bearer authentication, explicit local address, expected sender, local destination and size authorization.
- Add sender/receiver desktop screens and restricted commands; no remote restoration, discovery or resume.
- Add no-overwrite file publication and transport hash verification, independent TLS loopback tests and native test definitions.
- Add repository audit verifying committed content and reporting unused/pending entries without deletion.
- Update CI, mock browser tests and lab documentation. Preserve MR01/MPO1/MA01 format compatibility.
- Reference tests passed; native Rust, Windows, visual, mutation and physical QA remain unexecuted. No GA declaration.

# Changelog
## 0.4.0-alpha.1 — local repository workstream preview
- Add local encrypted repository, key wrapping and offline recovery token, fixed-size deduplicated chunks and generation manifests.
- Add verification, new-folder restoration, portable single-generation archive export/import, bounded parsing and read-back validation.
- Add read-only Windows build/profile and installed application registry inventory.
- Connect GUI to native commands; add mocked browser workflows and screenshot capture harness.
- Add independent key-wrap and archive framing checks and native tests.
- Native compilation, peer networking, Windows restoration, full QA and GA remain blocked. This version does not certify skipped roadmap milestones.
## 0.0.3 — feasibility source preview
- Add Rust experimental object envelope, frame parser, local approval/state rules, inventory reconciliation and adapter lexical checks.
- Add disabled-by-design Tauri React desktop shell and read-only Windows lab probes.
- Add independent reference vectors, eight passing reference tests and unexecuted Windows CI/mutation jobs.
- Preserve 0.0.2 design; clarify unconfirmed round-two decisions and incomplete native/hardware gates.
## 0.0.2 — engineering design
- Architecture, requirements, draft schema and initial QA matrix.
