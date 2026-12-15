# RFC-0002: Sign the installer?

| | |
|---|---|
| Status | Open |
| Opened | 2026-12-14 |
| Decision for | The owner |

## The question

The installer and the program are unsigned ([ADR-0013](../adr/0013-release-from-a-tag-as-a-pre-release.md)). Someone who downloads Migrasoft sees a Windows SmartScreen warning and has to choose to run it anyway. The README tells people not to bypass Windows' security warnings, which leaves them nowhere to go. Should releases be signed, and how?

## What is known

- The release workflow publishes `SHA256SUMS.txt` and two SBOMs. They let a careful person check a download. They do nothing about the warning.
- The app asks for administrator rights in two places: the installer, which installs for all users, and the restart when another user's profile is chosen. An unsigned program shows a yellow "unknown publisher" consent prompt in both.
- Signing needs a certificate that identifies the publisher, and a place to keep its key that the release workflow can use without the key being in the repository.
- A new certificate does not remove the SmartScreen warning at once: reputation builds with downloads. Which kinds of certificate skip that wait has changed over time and has to be checked when the choice is made.

Not known: what each route costs today, and whether this project qualifies for the free ones. Those are to be looked up, not assumed.

## Options

**A. Stay unsigned.** No cost. The warning stays, and so does the conflict with the README's own advice.

**B. A code-signing certificate from a certificate authority.** A yearly cost, and identity checks on the owner. The key has to live in hardware or a cloud service; the workflow needs a signing step.

**C. A cloud signing service** that holds the key and signs on request from the workflow. A running cost and eligibility rules; the simplest to fit into GitHub Actions.

**D. A signing programme for open-source projects.** Free where the project qualifies, with conditions on how releases are built.

Whichever is chosen, both the program and the installer are signed, and the release workflow verifies the signatures before publishing.

## Recommendation

**Stay unsigned while this is a pre-release, and sign before the label is dropped.** A pre-release that says "use test data only" is not where the warning does harm. A release that asks people to trust it with their only copy of a profile should not also ask them to click through a security warning. Look up options B to D when the [readiness review](../prr.md#what-must-be-true-to-drop-pre-release) is otherwise satisfied, and decide then with current prices and rules.
