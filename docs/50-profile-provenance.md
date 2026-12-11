# Identity-bound personal folder migration (0.10.19)

This increment addresses the missing source account binding in the restricted current-user merge. It does not implement account provisioning or full profile reconstruction.

## Capture

Personal preview now requires an eligible non-elevated current account (existing token SID and registry profile directory identity check). Resolve the selected Shell locations, check repository disjointness and overlap, guard each selected root, and bind the ordered locations, directory volume/file identities, SID and profile path into a keyed BLAKE3 approval. Capture repeats the preview, holds selected root guards through the operation and repeats the check before committing. This narrows path replacement risks but does not freeze live files or prove ownership of redirected data. Close applications before testing.

The optional `personal_origin` field is inside the encrypted authenticated manifest, with source SID, ordinary profile path and sorted selected known-folder names. Validation rejects invalid SID/path, noncanonical or unsupported selections, missing/extra roots and ACL-bearing combinations. No credentials or account tokens are archived. The path and SID are personal data visible to anyone who can decrypt the repository. Existing manifests lacking this field retain their old serialization and can be verified, exported and recovered into dedicated trees. New personal manifests require 0.10.19 or later; older clients reject the new field rather than ignoring it. The provenance is a statement from the trusted capture process, not an independent signature or Windows credential.

## Merge

Require a personal origin and matching selected folder, then resolve and verify the non-elevated destination user, local known folder under its profile, pinned ancestors and non-overwrite plan. Display both account identities. The authenticated approval includes source SID/path, destination SID, destination root identity, manifest hash and exact planned operations. The user explicitly approves the mapping; no automatic match by name. A generic or legacy generation cannot be live-merged; recover into a dedicated new directory and manually review/copy it instead. Existing files are not overwritten, source ACLs are not applied, and no automatic rollback is promised.

## Native acceptance (disposable Windows 11 VM)

1. Create two disposable standard local accounts; capture two small known folders in account A using the current app, export and import into a new repository under account B. Verify both account identities appear in the capture and merge previews. Check same-name file conflicts retain both files.
2. Change selected root or its directory identity after preview, or change account context, and confirm stale approval fails without publishing a generation. Test unavailable/redirected roots and elevated process rejection. Do not run against production user data.
3. Verify old and generic generations can recover into a dedicated tree but fail live-merge preview. Verify malformed origin and missing roots fail manifest validation. Run Rust archive round-trip and rejection tests plus the browser mock checks.
4. Confirm failures and retries do not overwrite existing data. Test Home/Pro, local/Microsoft accounts and compatible filesystems separately; do not mark a GA gate verified from this restricted test alone.

Native compilation and runtime execution were unavailable in this session. Independent reference tests model the provenance contract; they do not execute Rust or Windows APIs. Production VSS, account creation, Microsoft identity authentication, general ACL translation, full profile merge/rollback and broad native QA remain outstanding.
