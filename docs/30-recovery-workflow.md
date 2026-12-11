# 0.9.0 recovery workflow

Status: experimental source, not verified. Requirements CORE-007, RES-007, RES-013, RES-014, RES-016, RES-018, BAK-009. This is not a live migration or rollback engine.

## User flow

1. Open a local encrypted repository and list active generations. Select one generation to browse its authenticated manifest (200 entries/page; file data is not verified by browsing).
2. Select one to sixteen distinct generations for recovery in the displayed order. Use a new absolute review destination with an existing trusted parent. A separate `generation-<id>` folder is used for each generation. The preview contains ordered IDs, exact destination, file/directory counts, payload bytes and a repository-keyed approval. No content is extracted by preview.
3. Approve and initialize. All selected source content is authenticated before the output root is created. ACL-bearing generations are refused; unsupported platform metadata is refused by selective preflight. A job-specific lock and encrypted immutable plan are published in `.migrasoft-workflow`.
4. Re-enter the repository secret and explicitly approve each next step. Each command executes at most one generation using the existing journaled selective restore engine (whole generation). Completed outputs are checked before any subsequent step. The progress bar counts verified generations, not bytes or estimated completion time.
5. Close and reopen the application between steps, or inspect the workflow after an interruption. Enter the same repository and destination path. Use the existing workflow inspection action; it authenticates the stored plan and recomputes the child approvals. A `ready_to_commit` step means its child receipt and output verified but the parent receipt was not durably published. The next step records the missing receipt without reapplying the child. An interrupted child with a matching authenticated plan uses the selective restore recovery path. Unexpected or modified output blocks further work. A committed child that is missing also blocks further work.
6. To stop permanently, explicitly abandon the workflow. This writes an authenticated terminal marker; it never deletes output or temporary data. Abandonment is not rollback. Completed workflow output can be reviewed manually once all steps finish.

## Journal and locking

Repository read guard is held across planning and each execution. Job lock is held while inspecting or updating a workflow. Existing child lock is acquired for inspection, and the selective restore method acquires its own lock for execution. Do not directly invoke selective restore against workflow-managed children or use older versions concurrently. Paths and manifest approval are bound to canonical repository and destination paths, exact ordered generations and manifest hashes. Parent receipts are authenticated and bound to both workflow approval and generation ID. A source generation that is retired must be reactivated before the workflow can reopen. This is not a tamper-proof external ledger: an actor that can remove or roll back authenticated journal files can erase evidence, and a user with repository keys can create authenticated records. No claim of anti-rollback protection or hostile concurrent-writer safety.

## Restrictions and failures

- Trusted, quiescent local NTFS/Unix fixture directories only. No SMB, removable-storage durability certification, junction-safe hostile path traversal, or elevated writes. No mixed-version access.
- Source content is preflighted during initialization and each child recovery. A completed child is checked against its manifest, not a re-verification of all source chunks. No automatic space reservation; payload estimates omit staging and metadata. Existing repository size/manifest limits apply.
- A power loss before initial job or child plan publication can leave an unrecognized directory that requires manual investigation; never auto-adopt it. Directory fsync is not provided by the current Windows abstraction. Windows power-loss durability is unverified.
- Pending child staging files may include plaintext and are retained. Counts are reported; no cleanup is performed. Protect the output volume. Job plans and receipts are encrypted, but recovered contents are intentionally plaintext.
- Steps are synchronous within a worker thread. Pause or abandonment occurs only between generation steps; no mid-step cancellation. There is no live registry/application installation, profile merge, ACL application, deletion or general rollback.
- Completed child files, streams and supported metadata are verified using the existing restore verifier; full NTFS fidelity is not guaranteed. Abandonment can fail if the workflow cannot be safely authenticated/inspected, in which case leave the folder untouched for manual recovery.

## Acceptance evidence required

Run `cargo test --workspace`, the workflow integration test suite, Windows clean VM and NTFS crash-injection tests, browser mock tests and actual native WebView2 UI tests. Test lock contention across processes, restart after child publication before parent receipt, invalid receipt, missing/changed completed output, retired sources, stale approval, pre-existing destinations and full disk. Review screenshots with existing visual procedure. The supplied reference fixtures exercise analogous semantics in Python, not the native Rust runtime. Do not mark any GA gate verified until its required environment and tests pass.
