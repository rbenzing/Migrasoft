# ADR-0013: Release from a tag; stay a pre-release until run on real hardware

| | |
|---|---|
| Status | Accepted |
| Date | 2026-12-14 |
| Decided by | The owner |

## Context

The app writes to people's PCs. Its engine was replaced in one rework, and it has been run end to end on one PC with test files, not between two real PCs.

## Decision

- A release is made by pushing a tag named after the workspace version. The workflow refuses a tag that differs from it, runs the full validation, builds the NSIS installer, and publishes it with `SHA256SUMS.txt` and two CycloneDX SBOMs.
- CI fails while the manifests and the changelog disagree about the version.
- Versions before `1.0.0` are marked as pre-releases.
- The installer is **unsigned**. No signing key is in the repository.
- The product says it is a pre-release, in the README and the release notes, until it has been run on real hardware.

## Consequences

- Anyone can check a download against the published sums and see what it is made of.
- Windows SmartScreen warns about the unsigned installer. See [RFC-0002](../rfc/0002-sign-the-installer.md).
- What "run on real hardware" has to mean is in the [readiness review](../prr.md#what-must-be-true-to-drop-pre-release).
