# 0.0.3 technical feasibility status

## Decision provenance
Round one (name, license, scope, Windows x64, Tauri, portable EXE, accounts, etc.) explicitly approved. Round two was not separately submitted by the user; v0.0.2 assumed the listed options. They remain working defaults, not user-confirmed individual decisions. GUI-only, Home/Pro, 22H2+ source, supported destinations, mandatory encryption, password + optional recovery key, directory repo + single-file export, retention, rollback, preserve both, original app version preferred, manual session approval, optional update checks, SMB, no telemetry. Revisit prior to feature freeze. Current POC is compatible with these defaults.

## Actual scope
- Rust wire header codec and receiver-side ordering model. Payload semantic validation, TLS, bidirectional handshake, secure pairing, discovery, interface binding, transfer, checkpoint durability and authenticated completion not implemented. Receiver Finished means ordering only, never a verified migration.
- Rust object envelope and Argon2id derivation. No key slots, compression, repository publication, dedup, GC, recovery key, password unlock flow or cryptographic review. Public sealing allocates random instance ID; deterministic sealing is internal for vectors. Do not use experimental formats for real data.
- Rust inventory delta and journal eligibility logic over supplied inputs. No actual Windows USN IO, snapshots, scanner or repository.
- Rust in-memory restore state model. No filesystem operations, durable journal, rollback or recovery execution.
- Rust adapter lexical path checks, not integrated with a manifest parser or native handle-based resolver. JSON schema is a structural check only.
- Desktop preview renders disabled backup/restore controls and a read-only command returning compile-target status. Not connected to core engine. Windows build and visual/accessibility checks pending.
- Windows PowerShell capability and route probes are lab tools, not shipped runtime features. No elevation, firewall or system modifications. PowerShell unexecuted here.

## Validation evidence
The environment is Linux, lacks rustc/cargo and package network access; no native Rust compilation, Rust test execution, frontend dependency install, Tauri build, PowerShell test, visual, integration or mutation evidence. Eight Python reference tests ran successfully. They use cryptography and argon2-cffi and JSON Schema; no claim of Rust equivalence until Rust tests execute. The CI file is a proposed pipeline, not a completed CI run. Source is not an audited or release-ready build.

## New source decisions
Fixed POC binary object header (MPO1) and explicit protocol enum values, independent test vectors, separated desktop build from core workspace so core tests don't require WebView2. No product format freeze. No additional third-party plugin or network traffic. Tauri frontend uses plain CSS for preview, Tailwind integration remains optional at production design stage. Version pins are ranges; reproducible lockfiles outstanding.

## Next release gate
Compile core and desktop on Windows, run all native tests, address errors, commit locks, exercise physical USB4 and actual VSS requester proof. Implement authenticated temporary broker only after review. Complete settings matrix with build-specific capture/restore APIs. Do not declare P01–P12 complete until evidence is attached. No GA until every required gate is met.
