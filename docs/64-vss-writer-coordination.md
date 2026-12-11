# VSS approval writer coordination

The non-elevated approval lab first checks affirmative consent, the challenge and its age, current caller, directory plan and repository binding. It then takes the repository's existing non-blocking exclusive writer lock and checks the repository, caller, directories and remaining approval lifetime again. The returned lab state owns the writer lock and retained directory and repository handles. Refusal or contention consumes the pending approval. A rejection after locking releases the lock.

A first successful lock acquisition may initialize the normal persistent `writer.lock` marker. The approval lab never writes objects or publishes a generation. Windows coordination opens now reject final reparse points using the opened handle, preserving the existing lock format. Broker consent, native VSS capture and the production generation transaction remain open.

## Native acceptance

Use the disposable two-volume NTFS fixture in `docs/62-vss-repository-binding.md`. Run `cargo test -p migrasoft-core native_guarded_approval -- --ignored` and the repository coordination tests in a non-elevated Windows x64 session. The expanded fixture checks that a wrong challenge does not create the marker, another approval and repository reader cannot acquire the lock while the lease is held, and the reader can acquire it after release. A separate elapsed-time test should confirm that expiry during lock acquisition or revalidation leaves no generation and releases the lock. Native execution is pending.
