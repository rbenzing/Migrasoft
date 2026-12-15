# ADR-0014: Number the candidates for 1.0.0, and say plainly who is responsible

| | |
|---|---|
| Status | Accepted |
| Date | 2026-12-15 |
| Decided by | The owner |

## Context

The version number no longer said anything. Versions 0.10.1 to 0.10.73 counted work on an earlier design, most of which the rework removed, and the first release of the rework took the next number, 0.11.0. Nobody could tell from "0.11.1" how near the product was to done.

Two rules also disagreed. The changelog for 0.10.55 defined 1.0.0 as "completion of the scoped product code", with testing reported separately. [ADR-0013](0013-release-from-a-tag-as-a-pre-release.md) kept the product a pre-release until it had run on real hardware, and the release workflow tied that label to the number.

The scoped code is complete: profiles, application data and Windows settings, to a drive or to another PC. What is missing is evidence from PCs that people use, which the [readiness review](../prr.md) lists.

The README said "Pre-release. Use test data only." That asked people not to use the product for what it is for.

## Decision

- The next version is `1.0.0-rc.1`: a candidate for 1.0.0. It means the scoped code is complete and its verification is not. Later candidates are `rc.2` and so on.
- `1.0.0` is released when the readiness review's list is met, or when the owner decides which of its items the release can go without. Nothing but the version has to change for it.
- A version with a suffix is still marked as a pre-release on GitHub, as ADR-0013 decided.
- The product no longer says "use test data only". It says that the person using it is responsible, that it comes without warranty, and that nothing is claimed for it beyond the PCs it was tested on, which the readiness review names. The interface shows the version and no "pre-release" label.
- A release publishes the installer that CI built and validated, not a second build of the same commit.

## Consequences

- The number says where the product stands.
- The notice no longer keeps people away from real data, so the readiness review is now what a person relies on to judge the risk. It has to stay exact about what was checked and where.
- ADR-0013's rule that the README and the release notes call the product a pre-release is replaced by the notice. The rest of ADR-0013 stands.
- The installer is still unsigned. [RFC-0002](../rfc/0002-sign-the-installer.md) recommends signing before 1.0.0.
