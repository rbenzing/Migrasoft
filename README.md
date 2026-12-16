# Migrasoft

<div align="center">

[![Rust](https://img.shields.io/badge/Rust-1.89%2B-CE422B?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Tauri](https://img.shields.io/badge/Tauri-2-24C8DB?style=for-the-badge&logo=tauri&logoColor=white)](https://tauri.app/)
[![License](https://img.shields.io/badge/License-Apache--2.0-blue?style=for-the-badge)](LICENSE)
[![Buy Me A Coffee](https://img.shields.io/badge/Buy%20Me%20A%20Coffee-FFDD00?style=for-the-badge&logo=buymeacoffee&logoColor=black)](https://buymeacoffee.com/russellbenzing)

**One full backup of a Windows 11 PC, put back on the new one**

👤 **Profiles and folders** • 🧩 **Application data** • ⚙️ **Windows settings** • 🔐 **Optional password**

[Features](#-features) • [Screenshots](#-screenshots) • [Build](#-build) • [Use](#-use) • [Testing](#-testing) • [Limitations](#-limitations)

</div>

---

Migrasoft moves a person's setup from one Windows 11 PC to another. On the old PC you choose the user profiles and any other folders, the applications whose data to keep, and your Windows settings, then where they go: a drive, or straight to the new PC. On the new PC you choose what to put back. There is nothing to set up first, no schedule and no history to manage, and no cloud service, account or telemetry.

> **You use Migrasoft at your own risk.** It comes as it is, without warranty ([license](LICENSE)), and you are responsible for what you do with it. We make no claims for it beyond the PCs we have tested it on ourselves; the [production readiness review](docs/prr.md) says which those are and what was checked on them.

## ✨ Features

- **👤 Profiles and folders**: one or several user profiles, plus any other folders you add. Other people's profiles need administrator rights, which the app asks for only then. Hidden and system files stay hidden.
- **🧩 Applications**: programs cannot be moved between PCs, so Migrasoft carries each chosen application's data from `AppData`, without its caches, and the settings it keeps in your part of the registry, and lists what to install again on the new PC.
- **⚙️ Windows settings**: the signed-in user's theme, desktop picture, taskbar, region formats, mouse, keyboard and File Explorer settings are applied on the new PC; the ones it cannot apply are listed with their old values.
- **💾 One backup folder**: written to a USB stick or drive as one file, or as 2 GB parts on a FAT32 drive, which cannot hold a larger one. The app counts what it will carry first and refuses a backup that will not fit. When it is written, it is read back from the drive and checked, so a bad drive is found on the old PC.
- **🔁 Straight to the new PC**: over the same network, or a cable that Windows shows as a network connection (a USB transfer cable, Thunderbolt, Ethernet). The new PC shows an eight-digit code; typing it on the old PC sends the backup encrypted to that PC only, and the new PC restores it as it arrives, with no second copy.
- **🔐 Optional password**: on by default, at least eight characters. With one, the backup is encrypted (AES-256-GCM, key from Argon2id). Without one, anyone who has the drive can read it, and the app says so.
- **🧾 A plain result**: what was carried, what was skipped and why. Links and online-only cloud files are skipped and listed, never silently lost.
- **📸 Files in use**: started as administrator, Migrasoft reads from a Windows snapshot, so files that other programs hold open are included, for folders on built-in drives. Otherwise they are skipped and listed.
- **↩️ Careful restore**: each file is checked against its digest before it takes its real name. Files already on the new PC are kept unless you choose to replace them. Each profile goes to the profile of the same name; two are never put into one.

## 📸 Screenshots

<div align="center">

<a href="docs/screenshots/home-light.png"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/home-dark.png"><img src="docs/screenshots/home-light.png" alt="Home: two choices, back up this PC or restore to this PC" width="720"></picture></a>

**Two tasks.** Back up on the old PC, restore on the new one.

</div>

<table>
<tr>
<td width="50%" valign="top">

<a href="docs/screenshots/backup-profiles-light.png"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/backup-profiles-dark.png"><img src="docs/screenshots/backup-profiles-light.png" alt="Step 1: choose user profiles and add other folders"></picture></a>

**1. Profiles and folders.** Whose files to carry, and any folders outside them.

</td>
<td width="50%" valign="top">

<a href="docs/screenshots/backup-applications-light.png"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/backup-applications-dark.png"><img src="docs/screenshots/backup-applications-light.png" alt="Step 2: choose applications; each shows whether its data was found"></picture></a>

**2. Applications.** Each one shows the data found for it, or that it is reinstall-only.

</td>
</tr>
<tr>
<td width="50%" valign="top">

<a href="docs/screenshots/backup-destination-light.png"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/backup-destination-dark.png"><img src="docs/screenshots/backup-destination-light.png" alt="Step 4: choose a drive and a password"></picture></a>

**4. Destination.** A drive and a password, or straight to another PC with a code.

</td>
<td width="50%" valign="top">

<a href="docs/screenshots/backup-complete-light.png"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/backup-complete-dark.png"><img src="docs/screenshots/backup-complete-light.png" alt="The result: what was carried and what was skipped, with reasons"></picture></a>

**The result.** What was carried, and what was skipped and why.

</td>
</tr>
<tr>
<td width="50%" valign="top">

<a href="docs/screenshots/restore-contents-light.png"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/restore-contents-dark.png"><img src="docs/screenshots/restore-contents-light.png" alt="Restore: choose what to put back and where"></picture></a>

**Restore.** What to put back, into which profile or folder.

</td>
<td width="50%" valign="top">

<a href="docs/screenshots/restore-complete-light.png"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/restore-complete-dark.png"><img src="docs/screenshots/restore-complete-light.png" alt="After a restore: files restored, settings applied and applications to install again"></picture></a>

**Afterwards.** Settings applied, and the applications to install again.

</td>
</tr>
</table>

<sub>The pictures are the real application window at its default size (1280×800) with mocked native commands and sample data, in your system's light or dark theme; no backup or restore is performed to make them. Regenerate them with `npm run screenshots` in `apps/desktop`.</sub>

## 🏗️ Build

Requires Windows 11 x64 with:

- stable Rust on the **MSVC** toolchain (1.89 or newer);
- Visual Studio or Build Tools with the **Desktop development with C++** workload and a Windows SDK;
- Node.js 26 and the WebView2 Runtime.

If your default Rust toolchain is GNU, run `rustup override set stable-x86_64-pc-windows-msvc` in the repository. The build needs network access for dependencies. From the repository root:

```powershell
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cd apps/desktop
npm ci
$env:CARGO_TARGET_DIR = Join-Path $PWD 'src-tauri\target'
npm run tauri -- build --no-bundle
```

This produces an **unsigned** executable at `apps/desktop/src-tauri/target/release/migrasoft.exe`. Leave out `--no-bundle` to also build the NSIS installer in `src-tauri/target/release/bundle/nsis/`. The installer installs for all users and so asks for administrator rights. No signing key is included; do not bypass Windows security warnings, and use a trusted build in a lab.

## 📦 Releases

`.github/workflows/release.yml` builds releases on standard GitHub-hosted runners. To publish one:

1. Set the new version in every manifest.
2. Add its `## <version> ` section to [`CHANGELOG.md`](CHANGELOG.md). CI fails while the manifests and the changelog disagree.
3. Push a matching tag:

```powershell
git tag v1.0.0-rc.1
git push origin v1.0.0-rc.1
```

The workflow then:

- rejects a tag that differs from the workspace version;
- runs the full validation workflow, which builds the NSIS installer `Migrasoft_<version>_x64-setup.exe`;
- publishes that same installer with `SHA256SUMS.txt` and two CycloneDX SBOMs (`*.cdx.json`: the Rust crates and the frontend packages that ship in the installer), using the changelog section as the release notes.

A version with a suffix, such as the release candidate `1.0.0-rc.1`, is marked as a pre-release on GitHub, as is any version before `1.0.0`. What the numbers mean is in [ADR-0014](docs/adr/0014-release-candidates-and-a-plain-notice.md). The installer is unsigned.

To test the pipeline without publishing anything, run the **Release** workflow by hand from the repository's Actions tab, on any branch. It validates, builds the installer and SBOMs and writes the checksums, then uploads them as a `release-preview` artifact for download instead of creating a release.

## 🚀 Use

Keep the old PC as it is until you have checked the new one. A backup is not a reason to wipe anything.

On the old PC:

1. Close your other applications, or start Migrasoft as administrator. Otherwise a file that is open in another program is skipped.
2. Choose **Back up this PC**, then the profiles and any other folders (type a path or use **Browse**), the applications, and whether to carry your Windows settings.
3. Choose a drive and a password, and start. The backup is one folder on the drive, named after the PC and the date. Or choose **Another PC** and type the code the new PC shows.
4. Read the result: what was carried, and what was skipped and why. The same is saved as `Migrasoft backup report.txt` on your desktop.

On the new PC:

1. Install the applications you need, sign in, and plug in the drive.
2. Choose **Restore to this PC**, open the backup (or choose **Receive from another PC** and read out the code), and choose what to put back and where.
3. Read the result: what was restored, which settings to set by hand, and which applications to install again. The same is saved as `Migrasoft restore report.txt` on your desktop.

If a backup or a restore fails, the screen says why and names the app's log, `%LOCALAPPDATA%\org.migrasoft.app\logs\Migrasoft.log`. The log holds times, folder names, counts and error messages, and never a password. Send it with a report of the problem.

## 🧪 Testing

```powershell
# from the repository root: the backup format, profiles, applications, settings and direct transfer
cargo test --locked --workspace
# the commands behind the wizard, and the snapshot worker run as the real app
cargo test --locked --manifest-path apps/desktop/src-tauri/Cargo.toml
# the wizard's screens in a browser, with the native commands replaced by sample data
cd apps/desktop
npx playwright install chromium
npm run test:ui
```

The snapshot test takes a real Windows snapshot only when it runs as administrator; otherwise it checks that the worker is refused and says so. The browser tests include accessibility checks in both themes.

None of these runs the finished program. [`real-app/app.mjs`](apps/desktop/real-app/app.mjs) does: it starts the built program, uses its window as a person would, and compares what comes back, file by file.

```powershell
# from apps/desktop, after a build; E: is a drive to write the backup to
node real-app/app.mjs files C:\Temp\carry
node real-app/app.mjs list C:\Temp\carry C:\Temp\carry.json
node real-app/app.mjs backup --app src-tauri\target\release\migrasoft.exe --folder C:\Temp\carry --drive E: --password "a test password"
node real-app/app.mjs restore --app src-tauri\target\release\migrasoft.exe --into C:\Temp\back --password "a test password"
node real-app/app.mjs same C:\Temp\carry.json C:\Temp\back
```

It carries only the folder it is given and does not apply Windows settings. Run it after changing a command, the engine or the wizard's flow. CI runs the Rust tests, lint, the browser tests, the dependency checks and the build on every push; see [`validation.yml`](.github/workflows/validation.yml).

## ⚠️ Limitations

- **Not validated between two PCs.** The app has been driven end to end on one PC with test files: a backup to a real USB drive, a restore from it, and a transfer between two copies of the app. No run on two physical PCs or with a real profile has been recorded yet. Do not rely on a Migrasoft backup as the only copy of important data.
- **Files in use need administrator rights.** Without them, a file another program holds open is skipped and listed. With them it is read from a Windows snapshot; this is tested with a real snapshot on the CI runner but not yet on other machines. The snapshot covers built-in NTFS drives; a folder on any other kind of drive is read where it is, and the result says so. Restarting as administrator from inside the app has not been tried on a real PC.
- **Programs are not moved.** Only their data and settings are, and only when a folder or registry key can be told from the application's name or its publisher's; the rest are listed to install again. Settings below Windows' own registry keys are not carried, which leaves out Microsoft Office's options, and Microsoft Store applications are not covered. A registry value that names the old profile's folder is made to name the new one; any other folder it names is left as it is. Application data and settings from the backup replace what a freshly installed application made for itself, unless you untick that on the restore screen.
- **Browser passwords stay behind.** Saved passwords and sign-ins in Chrome, Edge and similar browsers are locked to the Windows account on the old PC. Bookmarks, history and settings carry over.
- **Settings are the signed-in user's.** Other accounts' settings are not carried, and only some settings can be applied automatically: the theme, desktop picture, taskbar alignment and buttons, region formats, mouse, keyboard, File Explorer and accessibility-key options. Of a slide show or Windows Spotlight, the one picture showing is carried. Windows refuses a program's change to the Widgets button, so it is listed to set by hand. Start and taskbar pins, language, default apps, Wi-Fi and printers are not carried.
- **Direct transfer has not yet worked between two real PCs.** It works between two copies of the app on one PC. The first try between two PCs on the same Wi-Fi did not connect; the installer now lets the transfer through Windows Firewall on any kind of network, and the old PC tries again and says what to check, but that has not been tried on two PCs yet. Wi-Fi that keeps its devices apart, as many guest and office networks do, cannot carry a transfer: use a cable or a drive. A transfer that stops part-way leaves the files already restored in place.

## 📖 Documentation

- [What the product is and is not](PRODUCT.md)
- [Changelog](CHANGELOG.md)
- [Technical documentation](docs/README.md):
  - [Architecture (C4)](docs/architecture/c4.md): the parts and how they talk
  - [Data model](docs/data-model.md) and [entity relationships](docs/erd.md): what a backup holds
  - [Design documents](docs/design/README.md): how each part works
  - [Decision records (ADR)](docs/adr/README.md): what was decided and why
  - [Proposals (RFC)](docs/rfc/README.md): what is still open
  - [Production readiness review (PRR)](docs/prr.md): what is verified and what is not

## 📄 License

Licensed under **Apache-2.0**; see [`LICENSE`](LICENSE). Third-party dependencies have their own licenses. Product name and trademark clearance remain outstanding.

## ❤️ Support

If Migrasoft is useful to you, you can support the work:

<div align="center">

[![Buy Me A Coffee](https://img.shields.io/badge/Buy%20Me%20A%20Coffee-FFDD00?style=for-the-badge&logo=buymeacoffee&logoColor=black)](https://buymeacoffee.com/russellbenzing)

</div>
