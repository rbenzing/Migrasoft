# Named generation repair — 0.10.5

Requirements: BAK-012, BAK-020, RES-016 (partial). Source preview, not GA.

## Contract

A known exact generation ID, target repository, and separately unlocked matching donor (same repository identifier and key) are required. This workflow repairs a named missing or unauthentic **active** manifest even if a normal repository listing fails. It does not infer missing IDs from directory scans. A donor can be imported from a previously exported `.migra` archive. The target and donor must be disjoint. A valid authenticated target manifest, even one whose schema is not understood, must not be replaced. A target with that ID in `retired` must use retention recovery instead. A genuinely missing generation may have previously been removed; consent explicitly authorizes creating it as active. The donor must have the active manifest and every referenced chunk, with all file digests valid.

Preview holds both shared locks; execution takes target exclusive and donor shared locks. Approval is a keyed digest of the exact ID, repository paths, donor manifest digest, damaged target manifest digest or absence, and sorted repair candidates with corresponding donor and target ciphertext digests. On execution the entire preview is reconstructed; changed state rejects old approval. Target chunks already authentic are not replaced. Damaged bounded objects and manifest bytes are copied to randomly named quarantine entries and flushed before originals are removed. Missing chunks are published before the manifest. Every target file digest must pass before publication and the generation is verified again afterward. Existing ordinary repository publication and directory synchronization semantics apply. Disk capacity check includes replacements and quarantine. No password/key format or archive format changes.

## Boundaries and failures

Only trusted quiescent local repositories and cooperating current-version processes; not verified on SMB or removable media. No arbitrary damaged header, missing key, unsupported authenticated manifest, missing donor, unknown ID, or retired-manifest repair. The ordinary chunk repair remains a separate workflow. The action verifies the named generation, not unrelated generations; run repository audit separately. Interrupted repair can leave valid orphan chunks and preserved quarantines; re-preview, do not replay a stale approval or delete the quarantine. Native durability is not proven. Do not use GC while investigating a missing manifest, because chunks belonging only to that missing manifest may look unreferenced. Never use as the only backup of actual data.

## Acceptance (native, not run here)

1. Create a synthetic repository with one generation, export/import donor. Record ID. Remove target manifest and one chunk; preview, approve and recover; verify exact restored bytes.
2. Replace manifest and chunk with damaged bytes; preview; repair; inspect preserved quarantine contents and verify recovered generation.
3. Verify refusal of authenticated target, retired target, wrong ID/key, same directory, stale preview, invalid donor, missing donor chunk and unapproved requests. No valid data may be replaced.
4. Kill process between each quarantine, removal, replacement and publication step. Re-preview and verify prior generations. Test concurrent readers/writers, low space, filesystem errors, and physical power failure on supported media. These remain release blockers.
5. Exercise real desktop flow: explicit consent, exact ID, password re-entry, stale input handling, final verification, generation refresh and error reporting. Mock Playwright test authored; visual and native tests pending.
