# VSS approval repository binding

The non-elevated guarded approval lab now requires an existing Migrasoft repository. It checks the expected repository directories and opens the ordinary single-link header with write and delete sharing denied. It reads a bounded copy of the header through that handle and authenticates those exact bytes using normal repository unlock. The key is discarded immediately. The approval retains the header handle, its file identity and its digest.

Before consuming approval the lab rechecks the directory plan, reopens the header, and compares the original and reopened file identities plus the freshly read digest. It checks the directory plan again before returning the retained guards. Byte-for-byte copying a header to a different file cannot satisfy the identity check. Refusal drops the guards. Desktop preflight still reports directory candidacy without asking for a repository secret.

This test-only binding covers the repository header and checks that the expected directories exist. Production requires separate authority for repository contents and updates, trusted IPC and consent, and an authorized snapshot capture path.

## Native acceptance

In a disposable non-elevated Windows x64 session, set `MIGRASOFT_VSS_TEST_SOURCE` and `MIGRASOFT_VSS_TEST_DESTINATION` to test directories on separate NTFS volumes. Run `cargo test -p migrasoft-core native_guarded_approval -- --ignored`. The test creates a temporary repository within the destination, rejects an incorrect password, accepts the exact header, rejects a byte-identical copy on a different file identity, and verifies refusal and temporary fixture cleanup. Native execution is pending.
