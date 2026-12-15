# Design documents

One document for each part of Migrasoft: what it has to do, how it does it, what it refuses, what happens when something fails, and what it does not cover. The reasons for the larger choices are in the [decision records](../adr/README.md); the byte-level layouts are in the [data model](../data-model.md).

| Document | Covers |
|---|---|
| [Backup and restore](backup-and-restore.md) | From a selection to a backup folder, and from a backup to folders on the new PC |
| [Direct transfer](direct-transfer.md) | Finding the other PC, the code, and the backup over a connection |
| [Applications](applications.md) | Which data folders and registry keys belong to an application |
| [Windows settings](windows-settings.md) | The list of settings, the desktop picture, and applying them |
| [Snapshots and administrator rights](snapshots-and-elevation.md) | Files in use, the worker process, and restarting elevated |
| [The wizard](wizard.md) | The screens, the commands behind them, and the one job |

## Writing one

A design document describes what is built. A change that is still being argued is a [proposal](../rfc/README.md) until it is decided.

Keep to these headings, and leave out any that have nothing to say:

- **Purpose:** what this part is for, in a few lines.
- **How it works:** in the order things happen.
- **What it refuses:** inputs it will not act on, and why.
- **When something fails:** what the person is left with.
- **Limits:** what it does not do, stated plainly.
- **How it is tested:** and what the tests cannot show.
