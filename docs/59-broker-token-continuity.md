# Broker token continuity

The read-only UAC diagnostic records the token ID, authentication ID and modification ID from Windows `TOKEN_STATISTICS` for each endpoint, alongside the existing SID, session and elevation checks. Observation opens the primary token again after reading its identity. A change during observation or between handshake checkpoints fails the diagnostic. Each endpoint is compared to its own initial observation, allowing UAC endpoints to have distinct tokens. Local observations also require Windows to report that the calling thread has no impersonation token.

The existing diagnostic operation and wire messages are unchanged. The checks are observations at defined checkpoints. Production VSS still requires trusted user consent bound to a specific plan, caller access enforcement on the data, signed broker validation and a native capture and cleanup proof.

## Native acceptance

Run `cargo test -p migrasoft-winfs broker::tests` in a disposable Windows 11 x64 VM. The native tests check the token query, stable local observations and rejection while impersonating. Run the existing opt-in UAC diagnostic with same-account elevation and verify success. Exercise rejection on different-account elevation or peer exit. Use an instrumented lab build to change a token between handshake checkpoints and verify failure before further acknowledgement. Keep all native release gates open until results are captured.

Windows API reference: [TOKEN_STATISTICS](https://learn.microsoft.com/windows/win32/api/winnt/ns-winnt-token_statistics).
