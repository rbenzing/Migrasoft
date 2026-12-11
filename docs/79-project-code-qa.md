# Migrasoft v0.10.48 code QA

**Release decision: keep pre-alpha.** The tracked scope includes 8 implemented, 12 partial and 1 unimplemented features. No GA gate is verified. The source scan found no executable `todo!()` or `unimplemented!()` markers in the inspected application, Rust, lab and script paths. The documented implementation gaps are more substantial than placeholder functions.

## Defects corrected

- Desktop sibling workflows used identical React keys. Changing a repository, generation or mode could leave duplicate controls and stale panels in the DOM. Keys now identify the workflow as well as the state that should reset it.
- Browser tests now select the retention, installer and recovery workflow comboboxes by accessible role and exact name. The same suite initially reported 14 failures, uncovered the shared-key issue and now passes all 38 tests.
- The Windows approval test used direct FFI inside the safe core crate. Both VSS review paths now use the shared Win32 implementation. The `CreateFileW` declarations also agree on the pointer ABI.
- Strict Rust lint findings were addressed, including the capture budget passed through recursive backup. The peer protocol keeps its existing Ring TLS provider and wire behavior.
- An unquoted comma shifted the VSS release register into the wrong columns. Both the phase tracker check and readiness tool now reject malformed rows, with a regression test.
- Workspace Cargo, Tauri Cargo and npm dependency lockfiles are included. CI consumes the locked dependencies. Native release review, Rust advisory and license review, and SBOM generation remain open.

## What still needs implementation

| Area | Remaining source work |
|---|---|
| Production snapshot capture | Connect operation-specific consent and broker identity to a real approved source and repository. Enforce caller access on the snapshot and complete writer-aware capture, publication and cleanup. Existing VSS workflows are disposable synthetic labs. |
| Windows profile and filesystem fidelity | Broader account and profile reconstruction, general ACL ownership and inheritance translation, rollback, hard-link preservation and broader storage combinations. Current-user merge and protected restore remain restricted. |
| Application and developer migration | Broader inventory and installer reconstruction, functional verification and required adapter coverage. Docker has restricted local image export and load source. Container, volume and broader migration support remain open. |
| Transfer, incrementals and recovery | Automatic discovery, physical/interface binding, broader reconnect and cancellation, snapshot-fenced USN skipping and remaining durability and repair cases. |
| Release engineering | Complete native acceptance, mutation and security evidence, independent review, SBOM, signing and distribution. |

## Tests that require another environment

| Environment | Tests |
|---|---|
| Windows 11 x64 with the MSVC SDK | Build and run the portable Tauri EXE with WebView2. Run VSS capture/refusal and UAC Yes/No/Cancel/timeout, NTFS timestamps/ADS/ACL/sparse/compression, current-user profile and registry tests, MSI, WSL, Hyper-V on a supported host, interrupted recovery and native accessibility. |
| Windows 11 x64 with a disposable local Docker Engine | Run the actual adapter export and load, with a separately verified synthetic archive and image ID. The adapter connects to the Windows Docker Engine named pipe. A Linux container can exercise portable archive logic but cannot run this adapter. |
| Two Windows machines and physical transports | Verify USB4/Thunderbolt and bridge cable paths, Ethernet/Wi-Fi selection and reconnect, SMB, external-disk compatibility, interruption and performance. |

Use `scripts/windows-qa.ps1` for non-elevated Windows evidence and the separate elevated VSS lab in `docs/65-vss-native-acceptance.md`. Collect the native broker results using `docs/78-vss-broker-review-lab.md`. The Docker fixtures and commands are in `docs/42-docker-image-export.md` and `docs/43-docker-image-recovery.md`. Start native execution in disposable environments with synthetic data. Keep release gates open until their acceptance criteria have actual evidence.
