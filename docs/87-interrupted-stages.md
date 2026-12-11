# Recover interrupted repository writes

The Retention screen can preview and quarantine ordinary staging files left by interrupted repository object and manifest writes. The repository must open successfully with its secret. The preview targets only exact names emitted by repository publication under `objects` and `commits`. It binds approval to the repository path, file identities, sizes, and hashes. The operation is bounded to 1,024 files and 256 MiB per approved plan.

The caller re-enters the repository secret and approves the preview. Under the repository writer lock, Migrasoft recomputes the plan and verifies each stage. It publishes and verifies an exact copy under `repair-quarantine` before removing the staging name. If a previous attempt left a matching quarantine copy, a fresh preview can reuse that copy. A mismatched copy, changed stage, or empty plan refuses execution. Generations are never promoted or modified by this workflow.

The feature handles ordinary single-link stages inside a trusted repository. Foreign names stay in place. Linked, oversized, reparse, or stream-bearing candidates require investigation. Interrupted creation of a repository without a valid header also remains outside this workflow. Quarantine preserves data without reclaiming disk space. Ordinary authenticated orphan cleanup remains separately approved.

Code for production VSS traversal and recovery from damaged commits without a matching donor remains open. Native Windows execution evidence is tracked separately from code completion.
