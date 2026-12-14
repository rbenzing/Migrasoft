# Migrasoft progress

What is built, how it is tested and what is still open. [PRODUCT.md](PRODUCT.md) defines the product; [CHANGELOG.md](CHANGELOG.md) has the release notes.

## Rework: a simple full backup and migration tool (started 2026-12-14)

The owner reviewed the app and reset its scope; [PRODUCT.md](PRODUCT.md) is the definition. In short: choose user profiles (and any other folders), applications and Windows settings, choose a destination (a USB drive, or straight to another PC), start. No repository to set up, no incremental backups, no history.

**Why the engine was replaced, not pruned.** The old engine refused a backup of more than 20,000 files or 32 folder levels, so it could not hold a real Windows profile, and incremental backup and permission capture were woven into its central backup path.

**Decisions (owner, 2026-12-14).** Direct transfer over a USB cable or the same network, paired with a short code. Password optional, on by default. Administrator rights requested only when another user's profile is selected. Out-of-scope features are deleted.

| Step | State |
|---|---|
| 1. Format the Rust code with rustfmt and check it in CI | Done |
| 2. New backup engine: one stream, split into parts, compressed, encrypted | Done: `crates/migrasoft-core/src/backup/`, 31 tests |
| 3. Profiles and extra folders: list accounts, what to leave out, files in use, administrator prompt | Done: `profiles.rs`, `job.rs`, the room check, and `migrasoft-winfs/src/elevate.rs` and `snapshot.rs`. The snapshot is verified on the CI runner only |
| 4. Applications: data to carry and a reinstall list | Done in the engine: `applications.rs`. Restoring onto a different account name and the wizard's lists come with steps 6 |
| 5. Windows settings carried in the same backup | Done in the engine: `carry_settings` in `preference_restore.rs` |
| 6. The wizard, replacing the current 18 screens | Done: `apps/desktop/src/wizard/` and `src-tauri/src/wizard.rs`. Not yet run as the real app by a person |
| 7. Direct transfer: discovery, pairing code, the same stream over the network | Done in the engine and the wizard. Not yet run between two real PCs |
| 8. Delete the old engine, its screens, tests and documents | Done |
| 9. Run it on real hardware | Not started |

**The new engine (step 2).** A backup is one stream, so the same code writes to a drive or to another PC and there is no limit on the number of files.

- `stream.rs`: blocks of up to 1 MiB, compressed with Zstandard when that helps and sealed with AES-256-GCM using the STREAM construction (one key per backup, the block number and a last-block flag in the nonce), so blocks cannot be reordered, dropped or cut off unnoticed. Part files are 2 GiB by default so FAT32 drives work. With a password the key comes from Argon2id; without one a random key is stored in the header, which detects damage but protects nothing, and the interface must say so.
- `record.rs`: directories, files and named documents (for the application list and settings). A file is stored as it is read and closed with its size and BLAKE3 digest; one that stops being readable is closed as abandoned and the backup goes on.
- `tree.rs`: walks a folder into a backup and restores one. Links and junctions are never followed and online-only files are never downloaded; both are listed as skipped. Restore writes under a temporary name and renames into place after the digest check, and refuses to write through a link.

**Profiles and the backup job (step 3).**

- `profiles.rs` lists the accounts that have a profile folder, the signed-in user first. A profile backup leaves out `AppData`, which the applications step carries for the applications the user chooses, and `NTUSER.DAT` with the files beside it, which are the account's registry: locked by Windows and not transferable to another account. The hidden system junctions Windows keeps in every profile for old programs ("My Documents", "Application Data") are left out without being listed.
- `job.rs` turns a selection of profiles, other folders and documents into one backup. On a drive it is a folder written under a temporary name and renamed when complete, so a folder with a backup's name always holds a whole backup; a failed or cancelled run removes its own parts and nothing else. It refuses a folder chosen twice or inside another, a destination inside a folder being backed up, and a name already in use.
- `elevate.rs` restarts the app with administrator rights through the Windows consent prompt, for when another user's profile is chosen. This is the simplest design that asks only when needed: no secret passes between the two copies. Its cost is that the interface itself then runs elevated for that session; it loads only its own bundled files. The argument quoting is checked against Windows' own parser; the prompt itself cannot be tested automatically.
- Files in use and the room on the drive were open questions at this step; both are answered further down ("Room on the drive and a real percentage", "Files in use").

**Applications (step 4).** An installed program cannot be copied to another PC, so the backup carries each chosen application's data and a list of what was installed.

- `applications.rs` lists what Windows shows under "Installed apps" (without updates and system components, one entry per name) and finds each application's data folders under `AppData` from their names: a folder named after the application or one of its distinctive words (`Roaming\Zoom`), or a product folder inside a publisher folder (`Local\Google\Chrome`). Windows records this link nowhere, so the rules are a judgment and are written to miss a folder sooner than take someone else's.
- Checked against the 48 applications on the development PC, which changed the rules: `AppData\Local\Microsoft` holds files directly, so "Microsoft 365" was first given the whole folder, with Edge, Teams and Windows data. The large publishers' shared folders are now never one application's own, and Microsoft 365 has an explicit list of its folders (templates, signatures, dictionaries and each program's settings), because they are named after its parts. 17 of the 48 then had data found, including Chrome, Edge, VS Code, Slack and Docker Desktop.
- Data folders that no installed application claims (portable programs, command-line tools) are returned separately so the wizard can offer them.
- Chosen data travels inside its profile, so it lands in the right place on restore. Cache and crash-report folders inside it are left out (`Cache`, `Code Cache`, `GPUCache` and the like): they are often most of a browser's size and are rebuilt.
- The application list is stored in the backup as the `applications` document; on the new PC it is compared with what is installed there to show what to reinstall.

Limits to state in the interface: saved passwords and cookies in Chrome, Edge and other Chromium browsers are encrypted to the Windows account on the old PC and will not open on the new one, although bookmarks, history and settings carry over; browser sync or the browser's own password export covers those. An application whose folder is named after neither it nor its publisher is not matched (Brave, in `BraveSoftware\Brave-Browser`) and appears as reinstall-only unless the user picks its folder from the unclaimed list. Applications installed only for another user are not listed, because only the signed-in user's part of the registry is read. Microsoft Store applications keep their data under `Local\Packages`, which is not carried.

**Windows settings (step 5).** The settings the app already knew how to read are stored in the backup as the `settings` document, and `carry_settings` applies them on the new PC in one go.

- It reuses the write path the app already had and tested: only settings on the write list are changed, every one is checked before the first write, a failure part-way puts back what was changed, and nothing is written on a Windows older than build 22621. What is new is that it works from the backup's document, with no repository, generation or approval text. (The check that refused to write when "a policy controls these settings" is gone: see the QA pass below.)
- The result says which settings changed, how many were already the same, and which could not be applied (read from the old PC but not on the write list, or absent on this PC) with their old values, so the user can set those by hand.
- A settings document is checked when written and when read: a value outside a setting's range, as a damaged or forged backup might hold, is refused.

Limits to state in the interface: the settings are those of the signed-in user on the old PC, applied to the signed-in user on the new one; other accounts' settings are not carried, because their registry is not loaded. Of the settings read, the ones this app may write are the theme, mouse, keyboard and File Explorer options and the settings Windows exposes through its own programming interface; the rest are listed for the user to set by hand. Some take effect only after signing out.

**The wizard (step 6).** The 18 screens are gone. The app opens on two choices, Back up this PC and Restore to this PC.

- Backing up is five steps: profiles and other folders, applications, Windows settings, destination, and the run with its result. Restoring is three: choose the backup (those at the top of each drive are found automatically), choose what to put back and where, and the run with its result. Each step is one question that fits the window; long lists scroll inside their own panel.
- Defaults do the expected thing: the signed-in profile, every application, the settings, a password. A profile is restored into the signed-in user's profile unless another is picked; any other folder goes back where it was; files already on the new PC are kept.
- `wizard.rs` holds the fifteen commands behind it. One backup or restore runs at a time on its own thread; the interface asks for its status and can stop it. A profile path from the interface is accepted only if it is a profile on this PC that the app has the right to read, and a profile is only ever restored into a profile.
- The result screens say what was carried, what was skipped and why, which settings changed and which to set by hand, and which applications to install again.
- Checked by test at the time: 14 interface tests of both flows with mocked commands (defaults, every choice changed, a wrong password, a refused administrator prompt, failure, stopping, nothing chosen, no drive, no backup found), no accessibility violations on any of the 11 screens in either theme, keyboard operation and focus, and no window scrolling at 1280×800 and 1120×720. A native test runs a real password-protected backup and restore of a folder through the same commands and compares the files; CI now runs it on Windows.

Not yet done at this step: there is no folder picker (paths are typed), and the backup folder's date is in UTC while the restore screen shows local time. (The real app window has since been driven end to end: see the QA pass below.)

**Room on the drive and a real percentage (step 3, continued).** Before a backup writes anything it now counts what it will carry, with the same rules the backup itself uses and without opening any file. A backup that would not fit is refused with both numbers ("needs about 61.5 GB and the drive has 40.0 GB free") instead of failing an hour in. The count also gives the progress screen its total, so it shows a percentage, and it is recorded in the backup so that a restore shows one too. The count is an estimate: the backup is compressed and may need less, and files can change in between.

**Files in use (step 3, finished).** When the app has administrator rights, a backup or a transfer reads its folders from a Windows snapshot (the Volume Shadow Copy Service), in which a file that another program holds open is readable as it was at that moment. Without those rights nothing changes: such files are skipped and listed, and the destination step says how to include them.

- The snapshot is taken by a worker, a second copy of the app started with `--snapshot-worker`. It has to be its own process: the snapshot service needs process-wide COM security settings, which cannot be applied once the app's window has started. The app sends it the folders, the worker answers with the same folders inside the snapshot, and the snapshot lasts until the app closes the pipe, so it is removed when the backup finishes, fails or the app is closed. Only folder paths cross between the two.
- The worker calls the snapshot requester (`crates/migrasoft-winfs/vss/requester.cpp`), which checks the snapshot writers and cleans up after itself, with one volume per drive.
- A source in a backup can now be read from somewhere other than where it lives; the backup still records where it lives.
- If no snapshot can be taken (no administrator rights, a drive that is not fixed NTFS, the service refusing) the backup carries on from the live files and its result says why.
- Checked by test: the protocol in both directions; a program that is not the worker; and, running the real app program as the worker, a file held open with no sharing that cannot be read where it is but is read from the snapshot, which is gone afterwards. That last test takes a real snapshot only with administrator rights, which the CI runner has; on a developer's PC without them it checks that the worker starts, is refused by Windows and says so.

The first run on the CI runner (2026-12-14) took a real snapshot and found two faults, both fixed before this reached the main branch: the worker accepted a folder that does not exist and snapshotted its drive, because Windows names a volume even for a missing path, so it now refuses a folder that is relative, missing or not a folder before asking for a snapshot; and Windows makes one snapshot set at a time, so the two tests that may take one now take turns. A second backup program running at the same moment would be refused in the same way, and the backup then carries on without a snapshot and says so.

Not verified: a snapshot on any machine other than the CI runner; the app taking one from its real window (the wizard's own tests cannot, because the test program is not the app); drives that are not NTFS. The snapshot's creation cannot be stopped part-way from the wizard.

**Direct transfer, engine (step 7).** `transfer.rs` sends a backup straight to another PC.

- The new PC listens and shows an eight-digit code; the old PC connects and its user types the code. The two run SPAKE2, a password-authenticated key exchange, so both get the same key only if both used the same code, and someone watching or relaying the connection cannot try codes afterwards. Each side then proves it holds the key before any data moves, and the backup is sealed under that key with the same stream format as a backup on a drive. The key is stored nowhere.
- A wrong code uses one of three tries; after the third the new PC stops listening and a new code is needed. Something else connecting to the port is ignored and does not use a try. A PC that answers without knowing the code is sent nothing. Only addresses on a private network, a direct cable link or the same PC are accepted, in both directions.
- The new PC answers a broadcast question from the old one with its name and port, asked once per network adapter so that a cable link is covered as well as the Wi-Fi.
- The new PC restores directly from the connection, so it does not need room for a second copy, and tells the old PC when it has read everything.
- Checked by test over a real local connection: a backup sent with the right code is restored and confirmed; wrong codes, three wrong codes, a foreign client, an impostor, stopping the wait, and being found by name.

The key exchange needs `spake2`, whose curve library (`curve25519-dalek` 4.1.3) has an advisory, RUSTSEC-2026-0620: a bug in its AVX-512 backend. That version can only select the backend on a nightly compiler and releases are built on stable, so the advisory does not apply to them; `.cargo/config.toml` also forces the portable backend on any compiler, as the advisory recommends, and `deny.toml` records the exception and when to remove it. The alternative was a pre-release of `spake2` on the fixed curve library, which is a worse trade for a security path.

**Direct transfer in the wizard (step 7, continued).** The destination step now offers A drive or Another PC. For another PC it lists the PCs found waiting, takes an address typed by hand if none is found, and takes the code; no password is asked, because the code is what protects a transfer. On the new PC, Restore has Receive from another PC: it shows the code and this PC's addresses, then, once the old PC has connected, the same "what should be put back" screen as a restore from a drive, fed by the description at the start of the arriving backup. The old PC's progress pauses while the user chooses.

Checked by test: six interface tests (the PC found and chosen, a wrong code, an address typed by hand, a refused address, the code shown and the arriving backup put back as chosen, cancelling, a PC that cannot listen), accessibility scans of both new screens in both themes, and a native test in which a backup arrives over a local connection through the real receive commands, is described, and is restored where chosen.

Not yet done for direct transfer: a run between two real PCs and over a real cable. The new PC shows a Windows Firewall prompt the first time it listens, and the app can only tell the user to allow it. A transfer that stops part-way leaves the files already restored in place and is started again from the beginning; there is no resume. The sending side is exercised through its command only by the interface tests with mocked commands, because one process holds one job and cannot be both ends.

Checked by test: round trips with and without a password; wrong and missing passwords told apart from damage; any changed byte, swapped blocks, a missing part, a part from another backup and a stream cut short are all detected; 60,000 files in one backup; forged backups that name paths outside their roots or lie about counts and digests are refused; keep or replace existing files; cancelling.

Not yet covered: online-only cloud files on a real Windows machine, and throughput on real drives. On the development PC a 21,000-file tree backed up in 4 seconds, verified in 2 and restored in 35, in a debug build. (Junctions, locked files, long paths and the hidden and system marks are now tested on Windows: see the QA pass below.)

**The old engine removed (step 8).** Everything the wizard does not use is gone: the repository engine and its 100-odd commands, incremental backup, retention, repair, permission capture, the peer archive transfer, the installer, developer-export, WSL, Docker, Git and Hyper-V workflows, the privilege broker and its lab builds, the Python reference scripts, the phase tracker and its check, and the old documents and validation files. About 440 files.

- What stayed from the old code, because the new code uses it: the list of Windows settings and the code that reads and writes them, the password key derivation, the file-name check, and the Windows calls for the signed-in account, network addresses and system settings. Each was cut down to the part still used.
- The snapshot requester moved from the lab folder into the Windows crate and lost its lab half. It no longer prints progress lines: in the snapshot worker, standard output is the pipe the app reads the answer from, and those lines only stayed out of the answer because they were buffered until the worker ended.
- A settings document is now read only in the current list of settings. The two older lists were kept for backups made by the old engine, which this app can no longer open; every backup the wizard has written uses the current one.
- The version shown in the window is read from `package.json` instead of being typed a second time, and CI checks that the manifests and the changelog carry the same version, which the removed tracker script used to do.
- CI lost the jobs that built the labs, ran the reference scripts and ran the old benchmark. The mutation job's default scope is now the backup stream.

## QA pass (2026-12-14)

After the old engine was removed, the whole project was tested for gaps, partial implementations and missing code. Three kinds of test were used, because each finds what the others cannot.

- **The real app, driven end to end.** The app was started with its real backend and operated through its own window by a script: a backup of a test folder to a drive with a password; a restore with no password, a wrong one and the right one into another folder; and a direct transfer between two copies of the app on one PC, with a wrong code and then the right one. The restored files were compared with the originals. This had never been done before, and it is what found that Windows settings could not be applied on any real PC.
- **Five independent reviews** of the code, each by a reviewer given the files and not my conclusions: the backup format and restore; the direct transfer's security; the Windows layer and snapshots; every command against what the interface sends and expects; and the product's promises against the code.
- **New tests on a real Windows file system** for what only Windows has.

**Sound as it was.** Every command's name, arguments and results match between the interface and the backend. The key exchange, the sealing of the stream, and the checks against a damaged or forged backup (paths outside their folders, false counts, reordered or missing parts, oversized records) held up under review. Junctions are not followed and are not written through; a locked file is listed and the rest is carried; paths longer than 260 characters work.

**Found and fixed.** Each has a test unless noted.

- *Windows settings were never applied on a real PC.* A check meant to respect company policy refused to write whenever certain registry keys held anything, and every Windows PC keeps its own values there (the User Account Control settings, for one). The tests had replaced the registry with a stand-in, so they never met the check. The check is removed: these are the user's own preferences, the same values the Settings app writes, and a policy still decides what Windows does. The registry code is now also tested against the real registry, on a key of the test's own.
- *A finished backup could be deleted.* If the last step, renaming the backup's folder, was refused (a virus scanner reading the last part is enough), the whole backup was removed as if it had failed. It now retries for a few seconds and otherwise keeps the backup and says where it is.
- *A backup could fail at its very end* when many files with long paths had been skipped, because the list of them outgrew its record. The list is now bounded by size.
- *A direct transfer failed on a large profile.* The old PC counts what it will send after connecting, which takes minutes, and the new PC gave up after two. The new PC now waits for as long as the user does.
- *Cancelling did nothing while one PC waited for the other.* Closing the connection from another thread does not wake a waiting read or write on Windows; the tests for this took two minutes each until the waiting operation itself was cancelled. Cancelling now takes effect at once in all three waits.
- *"Everything was sent" could be forged* by something relaying the connection, because the confirmation was one unprotected byte. It is now a receipt made from the key.
- *One slow or silent connection could keep the new PC from answering the old one.* Each connection now has ten seconds in all to show that it knows the code.
- *Several profiles in one backup were all put into the signed-in user's profile by default,* mixing two people's files. Each now goes to the profile of the same name; a second profile with no namesake starts left out; and two things can never be given the same destination.
- *Work accounts were not listed.* Only local and domain accounts were recognised as people; Microsoft Entra ID accounts, which most company PCs use, were not, so on such a PC no profile could be chosen at all.
- *A fault inside a job left it "running" for ever,* refusing every later job until the app was restarted. A fault now ends the job as failed.
- *A folder that could not be read at all gave an empty backup that reported success,* and so did a snapshot that ended part-way. Both are now errors, and a backup read from a snapshot that did not last is not kept.
- *A large file could not be cancelled and showed no progress,* and a restore that left a profile out showed 0% and could not be stopped. Progress and cancelling now work inside a file and for what is read but not put back.
- *Hidden and system files came back visible,* so every folder's `desktop.ini` appeared. Both marks are now carried for files and folders.
- *Every reparse point was treated as a link.* Files in a cloud folder carry one, and through a snapshot the whole folder would have been skipped as "a link". Only symbolic links and junctions are links now. Not yet tried on a PC with OneDrive.
- *A file whose name is as long as Windows allows could be backed up but never restored,* because the temporary name was longer still.
- *A full drive during a restore* made every remaining file fail one by one and the restore end as done. It now stops with the reason.
- *Restarting as administrator from a standard account* would have run the app as the administrator whose password was typed: their profile "signed in", their settings carried. The restart is now offered only where it keeps the app the user's own; otherwise the user is told to sign in as an administrator.
- *The interface:* the application step could be passed before its list had loaded, silently carrying no application data; settings that could not be read showed "Reading…" for ever; a wrong code sent the user back to the start with every choice lost; several results said things the app could not know ("Nothing was left on the drive", "Files in use: skipped and listed below" with nothing skipped, "Already the same" for settings that were not applied); the same PC was listed once per network adapter; leaving a screen while a job was still stopping made the next job fail; reloading the window orphaned a running job.
- *Smaller:* the snapshot worker has a time limit and can be cancelled; a password must have at least eight characters; an extra folder that does not exist, or lies inside another, is refused at once and by name; the leftovers of a backup that was killed are not offered for restore; the installer installs for all users, so that a program running as the user cannot replace the app and wait for it to be given administrator rights; the desktop crate is now linted in CI.

**Still open.** Not fixed in this pass; each is a real gap.

1. *The restart as administrator has never been run.* The new copy now waits for the old one to close before opening its window, because the part of Windows that draws the window will not share its data between two levels of rights. That reasoning is from the documentation; only a person at the consent prompt can confirm it.
2. *The snapshot requester* (`vss/requester.cpp`): every failure reaches the user as "code 4"; any one unhealthy snapshot writer on the PC refuses the whole snapshot, although no writer's data is being backed up; a successful backup is reported to the writers as aborted; and about two fifths of the file is left over from the old engine. One folder on a drive that is not fixed NTFS refuses the snapshot for every folder, while the destination step says open files will be included.
3. *A backup on a drive is never read back* after it is written, so a failing or counterfeit USB stick is found only on the new PC. The check exists (`backup::verify`) and is not called. It would lengthen every backup.
4. *Restore has no way to ask for administrator rights,* and does not check the room on the new PC before it starts (it stops when the drive is full).
5. *Application data meets "keep the file on this PC".* The README tells the user to install applications first, so their fresh files already exist and the backup's are kept out. One choice covers personal files and application data alike.
6. *A restore is not flushed to the drive file by file.* After a power cut, a file can exist with the wrong contents, and a second run that keeps existing files would keep it.
7. *Lesser:* a USB hard disk is shown as "Local drive"; addresses of unplugged network adapters are listed on the new PC; names such as `aux.h`, which Windows 11 allows, are skipped; folder dates are not restored; the names in the application list are compared exactly, so a newer version with its number in its name shows as missing; the result screens are not saved anywhere; the window's minimum size may not fit a 1080p laptop at 150% scaling; the app identifier still ends in `.preview`.

**For the owner to decide.** These are about what the product is, not about faults.

- *Cable.* Direct transfer uses the network. A cable works when Windows shows it as a network connection: a USB transfer cable with its driver, a Thunderbolt or USB4 cable between two PCs, or Ethernet. An ordinary USB-C cable between two PCs does not make one, and Windows may treat a direct link as a public network, where the firewall prompt's "private networks" answer does not apply.
- *What "application state" leaves out.* Settings that applications keep in the registry (Office options, mail accounts, PuTTY sessions) are not carried, nor is anything from Microsoft Store apps, nor the Start and taskbar pins and the wallpaper picture. Documents moved off the profile (to `D:` or into OneDrive) are not found unless added as a folder, and files that are only online are skipped by design.
- *Windows settings.* 41 settings are read; 14 of them are the options of Sticky, Filter and Toggle Keys. Wallpaper, taskbar, region and language, default apps, Wi-Fi and printers are not among them.
- *A folder picker* needs one more dependency (the Tauri dialog plugin). Paths are typed today.
- *Version.* The rework is under "Unreleased" in the changelog and the version is still 0.10.73.
