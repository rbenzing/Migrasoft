# Production readiness review

Reviewed for version 0.11.1, on 2026-12-15.

## Verdict

**Not ready to be relied on. It stays a pre-release.**

The engine is well tested and has been run end to end through the real window, including to a real USB drive. But the product exists to move a person from one PC to another, and that has never been done: every run so far started and ended on the same PC, with test files. Until it has been, a Migrasoft backup must not be the only copy of anything.

| Area | State | Why |
|---|---|---|
| Backup format and restore | Verified by test and on one real drive | Forged, damaged and cut-short backups are refused; a 2.2 GB backup to a USB drive came back identical |
| Two real PCs | **Not verified** | No backup has been restored on a PC other than the one that made it |
| Direct transfer | **Not verified on hardware** | Tested between two copies of the app on one PC only |
| Windows settings | Partly verified | Applied for real on the CI runner only; never to a desktop someone uses |
| Application data and registry settings | Partly verified | The name rules were checked against one PC's 48 applications |
| Files in use (snapshots) | Partly verified | A real snapshot has been taken on the CI runner only |
| Restart as administrator | **Not verified** | Needs a person at the consent prompt |
| Security | Reviewed in development; no outside audit | See [security](#security) |
| Installer | Checksums verified; unsigned | Not installed and run as part of this review |
| Operability | Thin | The app keeps no log |

## What has been verified

### Automated tests, on every push

| Suite | Count | Where it runs |
|---|---|---|
| Engine (`migrasoft-core`) | 150 | Windows; the parts that do not need Windows also on Linux |
| Engine on a real Windows file system | 7 | Windows |
| Windows layer (`migrasoft-winfs`) | 24 | Windows |
| Command layer | 14 | Windows |
| Snapshot worker, run as the real program | 2 | Windows, with a real snapshot where the runner has administrator rights |
| Interface, in a browser with sample data | 86 | Linux |

CI also checks formatting, lints with warnings as errors in both Cargo workspaces, checks every dependency's licence and advisories with `cargo deny`, and checks that the manifests and the changelog carry the same version. A mutation-testing job for the backup stream runs on request.

What these tests cannot show: the interface tests replace the commands with sample data, so they never touch the real backend. The settings tests ran against a stand-in for the registry until a run of the real app showed that settings could not be applied on any real PC.

### Runs of the real app

| What | Where | Result | Date |
|---|---|---|---|
| Backup of a test folder to a drive with a password; restore with no, a wrong and the right password | Development PC, through the app's own window, driven by a script | Restored files identical | 2026-12-14 |
| Direct transfer between two copies of the app, with a wrong code and then the right one | Development PC | Restored files identical | 2026-12-14 |
| Folder picker, restore report on a desktop that OneDrive has moved, window larger than the screen | Development PC | As designed | 2026-12-14 |
| 2.2 GB that does not compress, with settings, to a 115 GB removable USB drive (NTFS) | Development PC | Two parts written, read back and found whole in five and a half minutes; found by the restore screen on its own; restored identical, compared file by file and by SHA-256 | 2026-12-14 |
| The development PC's own application registry keys (33 keys, 285 values) written into a scratch key and read again | Development PC | Identical in every byte | 2026-12-14 |
| A real profile backed up to a USB drive, 39 GB | The owner's PC | Worked, in about an hour; 2 GB parts on an NTFS drive | 2026-12-16 |
| Direct transfer between two real PCs on the same Wi-Fi, by typed address | The owner's two PCs | **Did not connect.** The message was not recorded. Changes followed ([ADR-0016](adr/0016-the-installer-lets-a-transfer-through-the-firewall.md)), not yet tried there | 2026-12-16 |
| 2.5 GB, with one file of 2.5 GB, to the 115 GB USB drive (NTFS) | Development PC | One part file of 2.69 GB; written and read back from the drive in 134 s; restored identical, compared file by file | 2026-12-16 |

### Changes to a real Windows, on the CI runner only

| What | Result |
|---|---|
| A snapshot of a drive, and a file held open read from it | Passed; the snapshot was gone afterwards |
| The short date format and the taskbar alignment changed and put back | Passed |
| A bitmap, a JPEG and a PNG each set as the desktop picture and read back | Passed |

The CI runner is a server edition of Windows with nobody at its desktop. It shows that Windows accepts the calls. It does not show what a person sees.

## What has not been verified

Each is a real gap, in the order it matters.

1. **Two real PCs.** A backup made on one PC and restored on another, with a real profile, real applications and settings applied. This is the product.
2. **Settings on a desktop someone uses.** Whether the taskbar, open windows and running programs follow a change at once, and whether anything looks wrong afterwards.
3. **Direct transfer between two machines,** over Wi-Fi and over a cable. The owner's first try did not connect; the changes made for it, among them the installer's firewall rule, have not been tried on two PCs.
4. **Windows spotlight on the new PC.** Whether it later replaces a carried desktop picture. See [RFC-0003](rfc/0003-desktop-picture-and-windows-spotlight.md).
5. **The restart as administrator.** The new copy is designed to wait for the old one to close; only a person at the consent prompt can confirm it works.
6. **Snapshots outside CI,** and cloud folders such as OneDrive read through a snapshot.
7. **A FAT32 stick.** The 2 GiB parts are now written only on FAT drives; every real drive tried was NTFS.
8. **A large real profile, since the drive writes changed.** The owner's 39 GB took about an hour before them; memory has not been measured.
9. **The published installer,** installed and run, and uninstalled, and the firewall rules it adds and removes.
10. **The application name rules on other PCs.** They are a judgment, checked against one PC.

## Security

**What protects a backup.** AES-256-GCM in the STREAM construction, a key from Argon2id when there is a password, and a key bound to the backup's header. A backup with no password can be read by anyone who has it, and the interface says so. See [ADR-0003](adr/0003-optional-password-on-by-default.md).

**What protects a transfer.** SPAKE2 with an eight-digit code, three tries, proof of the key in both directions before any data, nearby addresses only (private ranges, cable links and the networks the PC is on), and a receipt made from the key. The installer opens the transfer's one port in Windows Firewall to those addresses only ([ADR-0016](adr/0016-the-installer-lets-a-transfer-through-the-firewall.md)). See [ADR-0004](adr/0004-pair-a-direct-transfer-with-a-code.md).

**What protects the new PC from a backup.** Every name, count and digest is checked before anything is written; settings outside their ranges and registry keys outside the applications' own are refused whole. See [what a reader refuses](data-model.md#what-a-reader-refuses).

**What protects the PC from the interface.** It can only call the app's commands, and each checks what it is given.

**Elevation.** Requested only when another user's profile is chosen. The installer installs for all users, so that a program running as the user cannot replace the app and wait for it to be elevated.

**Supply chain.** Dependencies are pinned by lock files, checked for licence and advisories in CI, and listed in two SBOMs with every release. One advisory is accepted with a reason and a date to revisit it: [ADR-0012](adr/0012-accept-the-curve-library-advisory.md).

**What is missing.**

- No security review by anyone outside the project. The backup format, the transfer and the Windows layer were each reviewed during development, and what those reviews found was fixed; that is not an audit.
- The installer is unsigned. See [RFC-0002](rfc/0002-sign-the-installer.md).
- The mutation-testing job covers the backup stream only, and runs on request.

## Data safety

| Risk | What the app does |
|---|---|
| A bad or counterfeit drive | The backup is read back from the drive and every file checked, before the person leaves the old PC |
| A backup that will not fit | Counted first and refused with both numbers |
| A backup cut short | Written under a temporary name; never offered for restore |
| A power cut during a restore | Each file is whole or absent under its real name |
| Overwriting files on the new PC | Kept unless the person chooses to replace them. Application data is replaced by default, with a checkbox to turn that off |
| Two people's files mixed | Each profile goes to its namesake; two roots never share a destination |
| A setting left half applied | All or nothing, with what was changed put back; when that fails, the settings to check are listed |
| Something silently not carried | Every skipped item is counted, and the first 2,000 are listed with the reason |

Not covered: the old PC failing during a backup, and a drive that fails between the read-back and the restore. The only protection against those is keeping the old PC as it is until the new one has been checked, which is why the README says not to rely on a backup as the only copy.

## Operability

- **There is no log.** What the app knows about a run is on the result screen and, for a restore, in `Migrasoft restore report.txt` on the desktop. A person reporting a problem has nothing else to send. A backup's result is not saved at all.
- **No telemetry, no account, no update check.** A new version has to be downloaded by hand.
- **Failures say what happened** in the person's terms and name the file, folder or step. A failed snapshot names the step and Windows' own code.
- **One job at a time,** which can be stopped at any point, including inside a large file and while waiting for the other PC.

## Performance

Measured on the development PC only.

| What | Result |
|---|---|
| 21,000 files backed up, verified and restored (debug build, internal drive) | 4 s, 2 s and 35 s |
| Flushing each restored file to the drive before it takes its name | About 0.55 ms a file: two minutes in 200,000 files |
| 2.2 GB that does not compress, to a USB drive and read back | Five and a half minutes (2026-12-14, before the change below) |
| The engine alone, 3.2 GB in 20,000 files, nothing written | 15 s, about 200 MB/s on one processor |
| The same 3.2 GB to the internal SSD, and read back | 21 s and 6 s |
| The same 3.2 GB to the 115 GB USB stick, whose own sustained write speed is 20 MB/s | 421 s before [ADR-0015](adr/0015-size-parts-by-the-drive-and-write-in-whole-pieces.md), 128 s after; read back from the drive in 23 s |
| A real 39 GB profile to a USB drive | About an hour, on the owner's PC, before ADR-0015 |

Not measured: a real profile since ADR-0015, a transfer over Wi-Fi, or memory in use. Blocks are 1 MiB and documents at most 16 MiB, so memory should not grow with the size of the backup; that has not been measured either.

## Compatibility

| | |
|---|---|
| Windows | 11, x64. Applying settings needs version 22H2 (build 22621) or later; an older Windows is refused |
| Needs | The WebView2 Runtime, which Windows 11 includes |
| Not built | ARM64 |
| Old backups | The format is unchanged since 0.11.0, and settings saved by 0.11.0 are upgraded when read. Backups from 0.10.x and earlier cannot be opened |
| Both ends of a transfer | Must run a version that speaks the same transfer version |

## Release and rollback

- A release is a tag. The workflow validates, builds the installer, and publishes it with checksums and SBOMs. See [ADR-0013](adr/0013-release-from-a-tag-as-a-pre-release.md).
- 0.11.0 and 0.11.1 were each checked after publishing: the installer and both SBOMs hashed to what `SHA256SUMS.txt` and GitHub report.
- **Rolling back** is installing the previous version. A backup made by 0.11.1 has the same stream version as 0.11.0 and opens there, but 0.11.0 does not apply its Windows settings, which are saved with a newer list. If the stream version ever changes, an older app refuses the newer backup with a clear message and never misreads it.
- The format's rules are in the [data model](data-model.md#compatibility).

## What must be true to drop "pre-release"

- [ ] A backup made on one PC is restored on a second PC, with a real profile, and the person's files, application data and settings are checked there.
- [ ] The same over a direct transfer, on Wi-Fi and on a cable.
- [ ] Settings applied to a desktop in use, with nothing looking wrong afterwards and after signing out and in.
- [ ] [RFC-0003](rfc/0003-desktop-picture-and-windows-spotlight.md) answered by a test and closed.
- [ ] The restart as administrator run by a person, and a snapshot taken from the real window.
- [ ] A backup to a FAT32 stick, larger than 4 GiB.
- [ ] A profile of at least 50 GB backed up and restored, with time and memory noted here.
- [ ] The published installer installed, run and uninstalled on a clean Windows 11.
- [ ] [RFC-0002](rfc/0002-sign-the-installer.md) decided.
- [ ] The README's "use test data only" replaced by what was verified.

Record each run in the tables above, with the date and where it was done, as it happens.
