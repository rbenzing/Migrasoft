# VSS lab plan-bound decision

The non-elevated review lab now converts the native dialog answer into a fixed 72-byte internal record. It contains ASCII `MSV1`, operation byte 1, response byte 2, a decision byte, a zero reserved byte, the 32-byte pending challenge and the 32-byte approval scope digest. The verifier accepts only the exact affirmative record. A different size, response direction, decision, challenge or digest causes refusal before any writer-lock acquisition.

The scope digest covers the caller SID, session and process, the full candidate preview and a digest of the source census and destination repository observations. Repository observations cover the authenticated header digest and the identities of the header and both publication directories. The existing routine still reobserves the source, repository and caller and checks expiry before and after locking.

The frame is generated and checked in the same non-elevated test process. It carries no path strings or secrets and is neither a signed attestation nor a privilege grant. Any future transport needs authenticated endpoints, independent context verification and a trusted consent path. The read-only broker diagnostic is unchanged.

The portable reference tests validate the layout and mismatch handling. The Rust tests cover exact comparison, changed scope with the same challenge, and an ignored Windows fixture case that verifies a wrong scope does not create a writer marker. Native execution is pending.
