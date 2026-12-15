# Snapshots and administrator rights

Code: [snapshot.rs](../../crates/migrasoft-winfs/src/snapshot.rs), [requester.cpp](../../crates/migrasoft-winfs/vss/requester.cpp), [elevate.rs](../../crates/migrasoft-winfs/src/elevate.rs), [main.rs](../../apps/desktop/src-tauri/src/main.rs). Decisions: [ADR-0007](../adr/0007-administrator-rights-only-when-needed.md), [ADR-0008](../adr/0008-snapshot-from-a-worker-process.md).

## Purpose

Include files that other programs hold open, and read other users' profiles, while an ordinary backup of one's own profile never shows a consent prompt.

## The three ways the program starts

| Arguments | Role |
|---|---|
| none | The app, with its window |
| `--snapshot-worker` | The snapshot worker. No window. Talks over standard input and output |
| `--after <process>` | A copy started as administrator. Waits for that process to close, then opens its window |

Anything else is a mistake: the program exits with code 2 and opens no window.

## Restarting as administrator

When another user's profile is chosen, the app offers to restart. It starts a second copy of itself through the Windows consent prompt and the first copy closes. The two must not have their windows open together: the part of Windows that draws them will not share its data between two levels of rights, so the new copy waits up to 15 seconds for the old one to close.

No password or other secret is handed over. The new copy treats its arguments as untrusted input.

The restart is offered only where it keeps the app the person's own. From a standard account the consent prompt asks for an administrator's password and would run the app as that administrator: their profile "signed in", their settings carried. There the person is told to sign in as an administrator.

## Taking a snapshot

```text
app -> worker   one folder per line, then an empty line
worker -> app   "ok", then the same folders inside the snapshot, one per line,
                then an empty line; or "error" and the reason
app -> worker   closes the pipe when it has finished reading
```

1. The worker refuses a folder that is relative, missing or not a folder. Windows names a volume even for a path that does not exist, so without this it would snapshot the drive of a folder that is not there.
2. It asks the Volume Shadow Copy Service for a snapshot of each drive involved, one volume per drive.
3. Programs that take part in snapshots are asked to get ready. One of them being in a bad state does not refuse the person a snapshot, because none of their own data is being backed up.
4. The worker answers with each folder's path inside the snapshot.
5. The backup reads from those paths. It still records where each folder really lives.
6. When the pipe closes, the worker reports the backup as finished and removes the snapshot.

The worker has ten minutes to make the snapshot, which is seconds on most PCs and minutes on a busy one, and it can be cancelled.

## What it refuses

- A request naming more than 64 folders.
- A folder on a drive Windows cannot snapshot: a USB stick, a network drive, a drive that is not NTFS. That folder is read where it lives, the others are still read from the snapshot, and the result names the ones left out.

## When something fails

| What happens | What the person is left with |
|---|---|
| No administrator rights | No snapshot. Files in use are skipped and listed, and the destination step says how to include them |
| The service refuses, or another backup program is making a snapshot | The backup carries on from the live files and the result says why. A failure names the step and Windows' own code, with the common ones put in words |
| Windows removes the snapshot early, as it does when the drive runs out of room for it | The backup fails and is not kept: what was read may not be whole |
| The app is closed or crashes | The pipe closes and the worker removes the snapshot |

## Limits

- The snapshot's creation cannot be stopped part-way from the wizard.
- **The restart as administrator has never been run by a person.** That the new copy must wait for the old one is from Windows' documentation.
- **A real snapshot has been taken only on the CI runner.**
- Cloud folders read through a snapshot are untried. Read without one on the development PC, a OneDrive folder's files appear as ordinary files and the online-only ones are recognised and skipped (33 of about 2,000). A snapshot shows such files differently.

## How it is tested

The protocol in both directions; a program that is not the worker; and, running the real app program as the worker, a file held open with no sharing that cannot be read where it is but is read from the snapshot, which is gone afterwards. That last test takes a real snapshot only with administrator rights, which the CI runner has; on a developer's PC without them it checks that the worker starts, is refused by Windows and says so.

The argument quoting for the restart is checked against Windows' own parser. The consent prompt itself cannot be tested automatically.
