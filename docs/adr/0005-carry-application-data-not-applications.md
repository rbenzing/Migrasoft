# ADR-0005: Carry an application's data and settings, not the application

| | |
|---|---|
| Status | Accepted |
| Date | 2026-12-14 |
| Decided by | The owner |

## Context

People expect their applications to come with them. But an installed program is files, registry entries, services and licences spread across the PC, and copying it to another PC does not reliably give a working program.

Windows records nowhere which folder or registry key belongs to which application.

## Decision

Migrasoft does not move programs. For each application the person chooses it carries:

- its **data folders** under `AppData`, without their caches;
- its **keys below the signed-in user's `Software` key**;
- its entry in a **list of what to install again**.

Folders and keys are matched to an application by name: its own name, a distinctive word of it, or its publisher's. The rules are written to miss a folder sooner than take someone else's. Windows' own keys (`Microsoft`, `Classes`, `Policies` and others) are never read into a backup or written from one.

On the new PC the data from the backup replaces what a freshly installed application made for itself, by default; the restore screen can turn that off.

## Consequences

- An application whose folder is named after neither it nor its publisher is not matched and is listed to install again only.
- Settings kept under Windows' own keys are left behind, which includes Microsoft Office's options. Microsoft Store applications are not covered. See [RFC-0001](../rfc/0001-office-store-apps-and-pins.md).
- Saved passwords and cookies in Chromium browsers are encrypted to the old Windows account and do not open on the new one. Bookmarks, history and settings carry over.
- Registry settings are one user's. They are put back only where that user's profile is put into the signed-in user's profile.
- The rules are a judgment and need checking against real PCs. See [applications](../design/applications.md).
