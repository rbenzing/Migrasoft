# Immutable repository and archive publication

Repository objects, generation manifests, the repository header, and encrypted archive exports now use a shared staged-write helper. It writes and flushes a new sibling file before exposing the final name. Windows uses a same-directory write-through move without replacement or cross-volume copy. The reference path uses an atomic hard-link publication, removes the staged name, and syncs the directory where supported. Its filesystem must support hard links.

The staged file is owned only after create-new succeeds. A failure while streaming or publishing cleans up the owned stage when possible. An existing final name survives even if it appears after the initial check. Active and retired exports both use this helper, and the archive format is unchanged. The caller-owned synthetic VSS commit also uses it through the normal repository object and manifest paths.

The Windows flag requests write-through. Power-loss behavior still depends on the filesystem, device and protocol. Interrupted processes can leave staging remnants. Automatic recovery of those remnants, crash reconciliation and production VSS capture of approved real sources remain open.

## Filesystem metadata inspection

The Windows inspector now obtains volume identity and capabilities from its opened entry handle. The desktop shows the filesystem and volume GUID, and whether the volume supports sparse files and compression. Ordinary paths on mapped remote drives are refused. The probe checks for inconsistent observations before returning native details. Link count and streams remain visible, and unavailable security information is reported separately. This finishes the read-only local inspection workflow. Archiving and restoring all NTFS semantics remains separate product work.
