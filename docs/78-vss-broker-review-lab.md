# Elevated synthetic VSS broker review

The opt-in transport example adds `--run-scope-review`. After same-account UAC and the pinned-peer checks, the elevated worker derives the expected fixed scope digest locally and refuses any other digest. It displays a native Yes, No and Cancel dialog for the synthetic action with No selected by default. After the response it reobserves both endpoint tokens before sending its result.

The review uses operation 3 on the existing bounded transport. The response contains the session, the exact original 64-byte challenge and scope binding, and a decision byte. The caller accepts only the matching operation, session and binding with decision 0 or 1, then completes the peer checks and acknowledgement. The handshake is bounded to 120 seconds after launch. A dialog left open past the handshake deadline can remain visible until dismissed. A late response cannot complete the exchange.

The review grants no authority over a real source, filesystem or snapshot. The desktop diagnostic and the synthetic echo operation keep their existing wire operation numbers. Real VSS authorization still requires re-establishing source and repository identity under the appropriate caller context and binding the trusted review to those observations.

## Native acceptance

Build and stage the transport executable as described in `docs/77-vss-broker-transport-lab.md`. From a non-elevated interactive shell, run `vss_broker_transport_lab.exe --run-scope-review` twice and use the same account for UAC. Choose No in the first review and Yes in the second. Verify the matching result on each run, then test Cancel and a review that remains open past the deadline. Native results remain pending.
