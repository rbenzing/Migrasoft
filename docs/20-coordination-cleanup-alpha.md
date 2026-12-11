# Repository coordination and orphan cleanup (alpha.12)

Status: source implementation, native tests authored but not run. Disposable data only.

## Coordination contract

- Public list, generation read, verification, export, full/selective restore, settings/app inventory reads, retention preview and cleanup preview hold a shared OS file lock for the entire repository operation. Backup commits, retention mutation, audit and cleanup hold an exclusive lock. Internal `_locked` methods never reacquire the lock. Create/import publish a new repository in a new directory, header last.
- `writer.lock` is now a permanent marker and lock inode (not a stale writer sentinel). A missing marker is initialized with create-new semantics; initialization races fail safely. A legacy/incomplete/unknown marker is refused, never truncated or bypassed. An interrupted initial marker write may require offline investigation. Closing the handle releases the OS lock; the marker remains. A reader may initialize the marker and requires write access to it. Windows share mode does not permit deletion while an open handle exists. Never unlink a coordination file to resolve contention. Retry a busy operation after the other operation finishes.
- This is advisory cooperative locking using fs2 (https://docs.rs/fs2/0.4.3/fs2/trait.FileExt.html). Old writers fail because they cannot create `writer.lock`. Old readers ignore it. **No mixed-version operation or downgrade, external editing, or SMB cleanup** until validated. Local trusted storage only; lexical path checks do not defend against malicious concurrent directory replacement.

## Orphan cleanup

1. With shared access, authenticate every active and retired manifest and verify each referenced file. Collect a bounded reachability set. Reject duplicate commits, incomplete/pending or unknown entries, invalid object names and unauthenticated orphan objects. Do not delete any commit or pending file.
2. Produce a keyed approval hash over the domain, repository identity and canonical path, sorted manifest identities and exact authenticated commit byte digests, and sorted orphan identities, sizes and ciphertext digests. Display total stored bytes and count (not guaranteed disk allocation recovered). Candidate limit: 10,000; scans and objects are bounded.
3. Require explicit local consent and acquire exclusive access. Recompute the complete plan; if it differs, reject and request a new preview. Recheck candidate bytes before deleting each file. Sync the object directory where implemented. A partial I/O failure may leave some approved orphans removed; review and preview again. No committed or retired generation is deleted, and no referenced chunks are eligible.
4. Authentication does not establish that the repository is the only copy or that an orphan was not intended for a future backup. Use a separate backup before testing. A failed/uncommitted generation may have recoverable chunks that cleanup permanently removes. This operation is not automatic repair or retired-generation purging.

## Required native validation

Run the complete Rust suite on Windows and Linux, including two independent processes and interrupted writer/reader exit; test file-share violations, old readers, concurrent restores/retirement/GC, local NTFS, exFAT and SMB capability matrix, failure injection during marker initialization and each delete, and Windows durability after restart. The independent Python reference tests exercise only a model and Linux flock semantics. No GA gates are verified by them.
