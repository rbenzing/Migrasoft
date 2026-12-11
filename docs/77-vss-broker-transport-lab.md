# VSS UAC scope transport lab

The opt-in example sends 64 opaque bytes over the existing bounded local named-pipe handshake. It generates a random challenge and uses the digest of a fixed synthetic scope. The elevated same-executable worker echoes those bytes. The caller verifies the response mode, session and exact echo. Both endpoints retain the existing process, SID, session, elevation and token continuity checks. Distinct request, response and acknowledgement headers keep this transcript separate from the desktop diagnostic.

The example accepts no paths, secrets or scope values from the command line. The elevated worker does not interpret the payload or treat it as consent. The desktop still registers only the existing diagnostic operation. Production would require authenticating the observations on the receiving side, displaying the real operation in a trusted consent path, and authorizing access to the immutable source.

## Native acceptance

In a disposable Windows 11 x64 VM with same-account UAC available, build with `cargo build -p migrasoft-core --example vss_broker_transport_lab --features vss-broker-transport-lab`. Stage the resulting executable in a trusted administrator-controlled directory that the caller can read and execute. From a non-elevated interactive shell run `vss_broker_transport_lab.exe --run-scope-echo`, then accept the UAC prompt for the same account. The caller must print the matching worker and session. Repeat while declining UAC and verify the diagnostic fails. Windows CI is configured to type-check the example. Native execution and compilation remain pending.
