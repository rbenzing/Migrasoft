# Backup and restore

Code: [job.rs](../../crates/migrasoft-core/src/job.rs), [backup/](../../crates/migrasoft-core/src/backup/), [profiles.rs](../../crates/migrasoft-core/src/profiles.rs). Decisions: [ADR-0002](../adr/0002-replace-the-engine-with-one-stream.md), [ADR-0009](../adr/0009-a-restore-changes-nothing-unasked.md), [ADR-0011](../adr/0011-read-a-backup-back-after-writing.md).

## Purpose

Turn a selection of profiles, other folders and documents into one backup, and put a backup back into folders on another PC, without losing anything silently and without changing anything the person did not choose.

## How a backup is made

1. **Plan.** The selection becomes a list of sources. Each is a profile or a folder, with where it lives and, for a profile, which `AppData` folders to include.
2. **Count.** The sources are walked with the same rules the backup uses, without opening any file. This gives the files and bytes the backup is expected to hold.
3. **Check the room.** A backup that would not fit is refused with both numbers ("needs about 61.5 GB and the drive has 40.0 GB free").
4. **Take a snapshot,** if the app has administrator rights. See [snapshots](snapshots-and-elevation.md). A source is then read from the snapshot, while the backup still records where it lives.
5. **Write.** A folder named `<name>.partial` is created on the drive. The description is written, then the documents, then each source: directories and files in the order they are found. The backup is one file on NTFS, exFAT and ReFS, and parts of 2 GiB on any other drive. It reaches the drive in pieces of 8 MiB, each starting at a multiple of 8 MiB: a USB stick takes that several times faster than pieces of a block's odd size.
6. **Rename** the folder to its real name. If that is refused, as a virus scanner reading the last part can cause, it is tried again for a few seconds; after that the backup is kept under its temporary name and the result says where it is.
7. **Read back.** The backup is read from the drive from start to end and every file checked against its digest. It is read past Windows' cache, in pieces of 8 MiB, so that what is checked is what the drive gives back. The person can skip this.

### What a profile backup leaves out

- `AppData`, except the folders of the applications the person chose. See [applications](applications.md).
- `NTUSER.DAT` and the files beside it: the account's registry, locked by Windows and of no use to another account.
- The hidden junctions Windows keeps in every profile for old programs ("My Documents", "Application Data"). These are not listed as skipped.
- Cache and crash-report folders inside application data.

### What is skipped and listed

| Found | Reason shown |
|---|---|
| A symbolic link or junction | "a link or junction (not followed)" |
| An online-only cloud file | "an online-only file (not downloaded)" |
| A file another program holds open, with no snapshot | Windows' own message |
| A file that stops being readable part-way | Closed as abandoned; the backup goes on |
| A name that is not valid text | "a name here is not valid text" |

Every skipped item is counted. The first 2,000 are listed in the result.

## How a restore runs

1. **Open.** The header says whether a password is needed. The description and the documents are read, which is enough to show what the backup holds.
2. **Choose.** Each root gets a destination or is left out. A profile defaults to the profile of the same name on this PC, or to the signed-in user's when it is the backup's only profile. Any other folder defaults to where it was. Two roots cannot share a destination.
3. **Restore.** The stream is read in order. Each file is written as `.migrasoft-partial` beside its destination, its data checked against its size and digest, flushed to the drive, and renamed into place. Its dates and its hidden, system and read-only marks are then set.
4. **Finish.** Folders the restore created get their dates back at the end, because putting a file into a folder changes the folder's date. Then the settings are applied, the registry settings put back, and the list of applications compared with what is installed here.
5. **Report.** The result is shown and saved as `Migrasoft restore report.txt` on the desktop. A backup's result is saved the same way, as `Migrasoft backup report.txt`.

A file that is already there is kept or replaced as the person chose. Files in a profile's `AppData` follow the separate choice for application data, which defaults to replace.

## What it refuses

- A folder chosen twice, a folder inside another chosen folder, and a destination inside a folder being backed up.
- A profile path from the interface that is not a profile on this PC, or that the app may not read.
- Restoring a profile into anything but a profile.
- Writing through a link, or to a path outside the destination.
- A backup whose records are out of order, name a root that does not exist, or carry a file whose data does not match its digest. See [what a reader refuses](../data-model.md#what-a-reader-refuses).

## When something fails

| What happens | What the person is left with |
|---|---|
| The backup fails or is stopped | Its own part files are removed. Nothing else on the drive is touched |
| A source folder cannot be read at all | An error, not an empty backup that reports success |
| The app is killed during a backup | A `.partial` folder, which the restore screen does not offer |
| The read-back finds a difference | The backup is removed, with the reason |
| A file cannot be restored | It is counted and listed, and the restore goes on |
| The drive fills during a restore | The restore stops with the reason. It does not go on failing file by file |
| A restore is interrupted | The files already restored stay. Run again and they are kept |
| A fault inside a job | The job ends as failed, and the next one can start |

## Limits

- No resume. An interrupted backup starts again.
- No file permissions, alternate data streams or extended attributes are carried.
- The count is an estimate: files change, and compression may make the backup smaller.
- A backup records only its expected total, not the size of each root. The warning that a drive may be too small compares each drive with the whole backup.
- The engine seals and compresses on one processor, at about 200 MB/s on the development PC. A drive faster than that waits for it.
- Throughput on real drives has been measured on one USB stick: see the [readiness review](../prr.md#performance).

## How it is tested

Round trips with and without a password; a wrong and a missing password told apart from damage; a changed byte, swapped blocks, a missing part, a part from another backup, and a stream cut short; 60,000 files in one backup; forged backups that name paths outside their roots or lie about counts and digests; keep and replace; cancelling inside a large file. On a real Windows file system: junctions, locked files, paths longer than 260 characters, hidden and system marks, names like `aux.h`, and a file name as long as Windows allows.
