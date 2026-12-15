# ADR-0007: Ask for administrator rights only when they are needed

| | |
|---|---|
| Status | Accepted |
| Date | 2026-12-14 |
| Decided by | The owner |

## Context

Reading another user's profile needs administrator rights. So does taking a snapshot. Most people back up only their own profile and should not see a consent prompt for it.

## Decision

The app starts without administrator rights. When another user's profile is chosen, it offers to restart: it starts a second copy of itself through the Windows consent prompt, and the first copy closes. No password or other secret passes between the two.

The restart is offered only where it keeps the app the person's own. From a standard account, the prompt would run the app as the administrator whose password was typed, with their profile "signed in"; there the person is told to sign in as an administrator instead.

## Consequences

- An ordinary backup of one's own profile never prompts.
- For that session the interface itself runs elevated. It loads only its own bundled files and has no plugin permissions.
- The installer installs for all users, so that a program running as the user cannot replace the app and wait for it to be given administrator rights.
- The consent prompt cannot be tested automatically. The restart has not been run by a person yet: see the [readiness review](../prr.md).
