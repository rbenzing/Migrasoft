# The wizard

Code: [apps/desktop/src/wizard/](../../apps/desktop/src/wizard/), [wizard.rs](../../apps/desktop/src-tauri/src/wizard.rs). Decisions: [ADR-0001](../adr/0001-one-full-backup-in-a-wizard.md), [ADR-0010](../adr/0010-engine-without-unsafe-code-or-window.md). The product rules for the interface are in [PRODUCT.md](../../PRODUCT.md).

## Purpose

Ask one question at a time, in order, and say plainly what happened. The app opens on two choices: back up this PC, or restore to this PC.

## The steps

| Backing up | Restoring |
|---|---|
| 1. Profiles and other folders | 1. The backup: found on a drive, browsed to, or received from another PC |
| 2. Applications | 2. What to put back, and where |
| 3. Windows settings | 3. The run and its result |
| 4. Destination: a drive and a password, or another PC and its code | |
| 5. The run and its result | |

Defaults do the expected thing: the signed-in profile, every application, the settings, a password. Backups at the top of each drive are found without being pointed at.

## The commands

The interface can do nothing but call these. Each checks what it is given.

| Command | What it does |
|---|---|
| `wizard_overview` | This PC's name, the profiles on it, and whether the app is or can be elevated |
| `wizard_applications` | The installed applications, with the data and registry keys found for the chosen profiles |
| `wizard_settings` | The settings that would be carried, and which of them will be applied |
| `wizard_drives` | The drives, with their kind and free room |
| `wizard_find_pcs` | The PCs waiting to receive |
| `wizard_start_backup` | Starts a backup to a drive |
| `wizard_start_send` | Starts a backup to another PC |
| `wizard_find_backups` | The backups at the top of each drive |
| `wizard_open_backup` | What a backup holds, given its password |
| `wizard_start_restore` | Starts a restore from a drive |
| `wizard_start_receive` | Waits for another PC and shows the code |
| `wizard_continue_receive` | Tells a waiting transfer what to put back and where |
| `wizard_status` | The one job's state, progress and result |
| `wizard_cancel` | Stops the job |
| `wizard_save_report` | Saves a restore's report on the desktop, once |
| `wizard_choose_folder` | Opens the Windows folder picker over the window |
| `wizard_restart_as_administrator` | Restarts through the consent prompt |

## The one job

One backup or restore runs at a time, on its own thread. The interface does not hold the job: it asks for its status every 400 ms while it runs, and can ask it to stop.

- The status says what the job is doing (counting, writing, checking, waiting for the other PC, waiting for the person to choose), how far it is, and which file it is on.
- When the job ends, the status carries the result: what was carried or restored, what was skipped and why, what happened to the settings, and which applications to install again.
- Stopping works inside a large file, and while one PC waits for the other.
- A window that is reloaded finds the running job and stops it before offering anything else.
- A fault inside a job ends it as failed. It never stays "running".

## What the command layer refuses

- A profile path that is not a profile on this PC, or one the app may not read.
- A profile restored into anything but a profile; two roots into one destination.
- A folder that does not exist, is chosen twice, or lies inside another chosen folder, by name and at once.
- A password shorter than eight characters.
- A second job while one is running.

## The window

1280×800 by default, never opened larger than the screen, and as small as 960×600. From 1120×720 up the page does not scroll; below that a step's body scrolls while its buttons stay in sight. Long lists scroll inside their own panel.

## Limits

- The app keeps no log. The result screen and the restore report on the desktop are the only record of a run.
- The result of a backup is not saved as a file; only a restore's is.
- The interface is in English only.

## How it is tested

In a browser, with the commands replaced by sample data: both flows with every choice changed, a wrong password, a refused administrator prompt, failure, stopping, nothing chosen, no drive, no backup found, and direct transfer from both ends. Every screen is checked for accessibility (WCAG 2.1 A and AA) in both themes, for keyboard operation and focus, and for content drawn outside its box at 1280×800, at 1120×720 (also with a wider font) and at 960×600. A native test runs a real password-protected backup and restore through the same commands and compares the files.

Because the browser tests use sample data, they cannot find faults in the real backend. The real app is also driven through its own window by a script. That is how the faults in applying Windows settings, in the backup folder's date and in the settings count were found. See the [readiness review](../prr.md).
