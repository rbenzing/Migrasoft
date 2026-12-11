# Current-user personal folder backup — alpha.14

## Behavior and constraints

`SHGetKnownFolderPath` resolves eight fixed physical folder IDs for the calling user, with `KF_FLAG_DONT_VERIFY` and a null token; it does not create directories. The app reports errors per folder and checks local drive type, ordinary drive-path syntax, existing directories, ancestor reparse safety and canonical local path. No intentional cloud hydration, no other-user access, and no elevation. Local redirection can change the actual source path; the user sees this before consenting. Network/UNC/mapped drives are rejected in this specific personal-folder workflow. Directories on redirected or cloud-backed paths can still fail later because of offline placeholders/reparse points. No guarantee of no I/O by Windows providers. Never use with untrusted or concurrently changed trees.

`Repository::preview_personal` unlocks the repository and returns canonical selected paths and a keyed BLAKE3 approval of a versioned tuple (repository canonical path, ordered selection). `backup_personal` obtains an exclusive repository guard, resolves the paths again, compares approval, then captures via the existing walker. The approval binds the selection, not every file or account SID, and is not a cryptographic authorization boundary against a malicious local UI. Overlapping or identical selected paths and repository/source overlap are refused. Root folders are named by stable English category identifiers, with their creation/last-write metadata where supported. No plaintext staging. A final re-resolution rejects changed mappings before a single commit is published. Failed capture may leave encrypted orphan chunks; existing audit/cleanup can find them. No guarantee of a point-in-time snapshot; changes between individual file reads can go undetected, and path checks are not handle-relative or race-proof.

The existing generation format, archive, deduplication, new-directory restore and selective restore apply. This does not automatically install applications, write live profiles, map SIDs, preserve ACLs, ADS, hard-link identity or all NTFS attributes. Existing 20,000-entry / 4 MiB manifest / 50,000 reference experimental limits still apply. Exact root identity is not persisted. Native API compilation, Windows Home/Pro and redirected folder tests are mandatory before release.

## References
- Microsoft KNOWNFOLDERID: https://learn.microsoft.com/en-us/windows/win32/shell/knownfolderid
- Microsoft SHGetKnownFolderPath: https://learn.microsoft.com/en-us/windows/win32/api/shlobj_core/nf-shlobj_core-shgetknownfolderpath
- Microsoft KNOWN_FOLDER_FLAG: https://learn.microsoft.com/en-us/windows/win32/api/shlobj_core/ne-shlobj_core-known_folder_flag

## Acceptance evidence required
- Native read-only discovery on Windows Home and Pro with localized and redirected paths; no folder creation.
- Multi-root full and selective restore into disposable trees, repeated capture deduplication, empty folders, identical filenames, archive export/import.
- Refusal of stale approval, unavailable selection, nested/duplicate source, repository overlap, cloud placeholders, network drives, and failure in a later root without a committed generation.
- UI test: discovery, selection, preview path display, explicit authorization, stale selection invalidation and error handling. Visual/Narrator testing remains pending.
