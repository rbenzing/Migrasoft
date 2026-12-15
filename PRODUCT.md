# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Someone moving from one Windows 11 PC to another, or the person doing it for them (a family member or an IT technician handling several accounts on one machine). They know what a user account, an application and a USB drive are. They do not know, and should never need to know, how the backup is stored. *(Scope set by the owner, 2026-12-14. The earlier "developer or power user" description is withdrawn.)*

## Product Purpose

Migrasoft makes one full backup of a Windows 11 PC's people and their setup, and puts it on the new PC. It is a backup and migration tool, not a backup system: there are no schedules, no incremental backups and no history to manage.

What it carries:

1. **User profiles**: one or several accounts, with their files. The user can also add other folders that live outside a profile.
2. **Applications**: the state and history of the applications the user picks, and a list of what to reinstall.
3. **Windows settings**: the preferences that can be read and safely applied.

Anything else that is easy to carry may be added, but only inside this flow.

## The Flow

On the old PC:

1. Choose the user profiles, and add any other folders to carry.
2. Choose the applications to preserve.
3. Choose the Windows settings.
4. Choose where it goes: a USB stick or drive, or straight to another PC.
5. Start. The app does the rest and reports the result.

On the new PC: open the backup (from the drive, or by receiving it), choose what to put back, start.

There is nothing to set up first. *(Owner, 2026-12-14.)*

## Decisions

All confirmed by the owner on 2026-12-14.

- **Direct transfer** works over the same Wi-Fi or Ethernet network, or over a cable that Windows shows as a network connection: Ethernet, Thunderbolt, USB4, or a USB transfer cable with its driver. An ordinary USB-C cable does not connect two PCs, and the app says so. The new PC shows a short code; typing it on the old PC starts the transfer.
- **Password** is optional and on by default. With a password the backup is encrypted. Without one it is readable by anyone who has the drive, and the app says so.
- **Application data** from the old PC is put back over what a freshly installed application made for itself, by default; the restore screen has a checkbox to turn that off. The user's own files follow "keep" or "replace".
- **Application settings in the registry** are carried for the chosen applications, when a key below the user's `Software` key clearly belongs to one by its name or its publisher's, and are put back with the application data. Windows' own keys are never read or written. They are the signed-in user's, and go where that user's profile goes.
- **Windows settings** include the desktop picture, the taskbar's alignment and its search and Task View buttons, and the region's formats. Start and taskbar pins, default apps, Wi-Fi passwords and printers are left out: Windows does not let another program set them reliably.
- **Version 0.11.0** was the first of the rework, with the identifier `org.migrasoft.app`. The version is now `1.0.0-rc.1`: the scoped code is complete, and `1.0.0` follows when it has been checked between real PCs. *(Owner, 2026-12-15; see [ADR-0014](docs/adr/0014-release-candidates-and-a-plain-notice.md).)*
- **The product makes no promise it has not tested.** It says that the person using it is responsible, that it comes without warranty, and that nothing is claimed beyond the PCs it was tested on, which the readiness review lists. It no longer says "use test data only". *(Owner, 2026-12-15.)*
- **Folders are chosen** in the Windows folder picker, with a Browse button beside every path field. A path can still be typed.
- **A restore leaves a report** on the signed-in user's desktop, as a text file: what was restored, the applications to install again, the settings to set by hand and anything that was skipped. It is written without asking, and never over an earlier report.
- **A backup leaves a report** in the same way: where it went, what was carried and what was skipped. The app also keeps a log of what each run did, for reporting a problem, and names it when a run fails. *(Owner, 2026-12-15.)*
- **Administrator rights** are requested only when needed: when a profile other than the signed-in user's is selected. The app starts without them.
- **Out-of-scope features are deleted**, not hidden: incremental backups, generations, retention, audit and compare, Git, Docker, SQLite, WSL, Hyper-V, MSI installation and the permission laboratories.

## Constraints

- Windows 11 x64, as a Tauri desktop application with a React interface.
- Installed programs cannot be copied reliably between PCs. Migrasoft saves an application's data and lists what to reinstall; it does not move the program itself.
- How the backup is stored is an implementation detail. The words "repository", "generation" and "chunk" do not appear in the interface.
- The window is 1280×800 by default and never opens larger than the screen. It can be made as small as 960×600, so that it fits a 1080p laptop at 150% scaling. From 1120×720 up the page does not scroll; below that a step's body scrolls while its buttons stay in sight. *(Owner, 2026-12-14, replacing the 1120×720 minimum of 2026-12-13.)*
- Native Windows behavior has been checked on the development PC and on CI machines, not yet between two PCs that people use. The [readiness review](docs/prr.md) says what has been checked and where.
- Undecided: brand assets beyond the "Migrasoft" wordmark, and clearance of the name.

## Brand Commitments

The name "Migrasoft". No logo, palette or typeface has been declared binding.

## Evidence on Hand

Interface screenshots generated from the app with sample data, and an automated accessibility suite. There are no customer testimonials, usage data or benchmarks, and none may be invented.

## Product Principles

1. **Keep it simple.** One path, in order. A feature that is not on the path is not in the product.
2. **Nothing to set up.** The user picks what to carry and where; the app decides how.
3. **Plain words.** Profiles, applications, settings, drive, password. No storage vocabulary.
4. **Say what happened.** One progress screen and one result: what was carried, what was skipped and why.
5. **Safe by default.** Encrypted unless the user opts out, and nothing on the new PC is overwritten without the user choosing it.

## Accessibility & Inclusion

The interface is tested with automated WCAG 2.1 A and AA checks in light and dark themes and must keep passing them. Keyboard operation, visible focus, screen-reader names for every control and `forced-colors` support are expected.
