# Migrasoft

<div align="center">

[![Rust](https://img.shields.io/badge/Rust-1.89%2B-CE422B?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Tauri](https://img.shields.io/badge/Tauri-2-24C8DB?style=for-the-badge&logo=tauri&logoColor=white)](https://tauri.app/)
[![License](https://img.shields.io/badge/License-Apache--2.0-blue?style=for-the-badge)](LICENSE)
[![Buy Me A Coffee](https://img.shields.io/badge/Buy%20Me%20A%20Coffee-FFDD00?style=for-the-badge&logo=buymeacoffee&logoColor=black)](https://buymeacoffee.com/russellbenzing)

**One full backup of a Windows 11 PC, put back on the new one**

👤 **Profiles and folders** • 🧩 **Application data** • ⚙️ **Windows settings** • 🔐 **Optional password**

[Features](#-features) • [Screenshots](#-screenshots) • [Build](#-build) • [Use](#-use) • [Limitations](#-limitations) • [Documentation](#-documentation)

</div>

---

Migrasoft moves a person's setup from one Windows 11 PC to another. On the old PC you choose the user profiles and any other folders, the applications whose data to keep, and your Windows settings, then where they go: a drive, or straight to the new PC. On the new PC you choose what to put back. There is nothing to set up first, no schedule and no history to manage, and no cloud service, account or telemetry.

> **Pre-release. Use test data only.** The app is being rebuilt around this simpler flow; [PROGRESS.md](PROGRESS.md) has the plan and what is done. It has not yet been validated on real hardware.

## ✨ Features

- **👤 Profiles and folders**: one or several user profiles, plus any other folders you add. Other people's profiles need administrator rights, which the app asks for only then.
- **🧩 Applications**: programs cannot be moved between PCs, so Migrasoft carries each chosen application's data from `AppData`, without its caches, and lists what to install again on the new PC.
- **⚙️ Windows settings**: the signed-in user's theme, mouse, keyboard and File Explorer settings are applied on the new PC; the ones it cannot apply are listed with their old values.
- **💾 One backup folder**: written to a USB stick or drive as 2 GB parts, so FAT32 drives work. The app counts what it will carry first and refuses a backup that will not fit. One that fails or is stopped leaves nothing behind.
- **🔁 Straight to the new PC**: over a USB transfer cable or the same network. The new PC shows an eight-digit code; typing it on the old PC sends the backup encrypted to that PC only, and the new PC restores it as it arrives, with no second copy.
- **🔐 Optional password**: on by default. With one, the backup is encrypted (AES-256-GCM, key from Argon2id). Without one, anyone who has the drive can read it, and the app says so.
- **🧾 A plain result**: what was carried, what was skipped and why. Links and online-only cloud files are skipped and listed, never silently lost.
- **📸 Files in use**: started as administrator, Migrasoft reads from a Windows snapshot, so files that other programs hold open are included. Otherwise they are skipped and listed.
- **↩️ Careful restore**: each file is checked against its digest before it takes its real name. Files already on the new PC are kept unless you choose to replace them.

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

This produces an **unsigned** executable at `apps/desktop/src-tauri/target/release/migrasoft.exe`. Leave out `--no-bundle` to also build the NSIS installer in `src-tauri/target/release/bundle/nsis/`. No signing key is included; do not bypass Windows security warnings, and use a trusted build in a lab.

## 📦 Releases

`.github/workflows/release.yml` builds releases on standard GitHub-hosted runners. To publish one:

1. Set the new version in every manifest.
2. Add its `## <version> ` section to [`CHANGELOG.md`](CHANGELOG.md). `python scripts/check-phase-tracker.py` checks that the manifests and changelog agree.
3. Push a matching tag:

```powershell
git tag v0.10.73
git push origin v0.10.73
```

The workflow then:

- rejects a tag that differs from the workspace version;
- runs the full validation workflow;
- builds the NSIS installer `Migrasoft_<version>_x64-setup.exe`;
- publishes it with `SHA256SUMS.txt` and two CycloneDX SBOMs (`*.cdx.json`: the Rust crates and the frontend packages that ship in the installer), using the changelog section as the release notes.

Versions before `1.0.0`, and any with a suffix such as `-rc.1`, are marked as pre-releases. The installer is unsigned.

To test the pipeline without publishing anything, run the **Release** workflow by hand from the repository's Actions tab, on any branch. It validates, builds the installer and SBOMs and writes the checksums, then uploads them as a `release-preview` artifact for download instead of creating a release.

## 🚀 Use

Until the app has been validated on real hardware, try it only in a disposable Windows VM with test files.

On the old PC:

1. Close your other applications, or start Migrasoft as administrator. Otherwise a file that is open in another program is skipped.
2. Choose **Back up this PC**, then the profiles and any other folders, the applications, and whether to carry your Windows settings.
3. Choose a drive and a password, and start. The backup is one folder on the drive, named after the PC and the date. Or choose **Another PC** and type the code the new PC shows.

On the new PC:

1. Install the applications you need, sign in, and plug in the drive.
2. Choose **Restore to this PC**, open the backup (or choose **Receive from another PC** and read out the code), and choose what to put back and where.
3. Read the result: what was restored, which settings to set by hand, and which applications to install again.

## 🧪 Testing

Independent Python reference checks and the browser UI tests, which use mocked native IPC and are not Windows end-to-end tests:

```powershell
# from repository root; independent Python reference only
python -m pip install -r tests/requirements.txt
python tests/reference_vectors.py
python tests/repository_reference.py
python tests/peer_reference.py
python tests/recovery_reference.py
python tests/settings_reference.py
python tests/winfs_reference.py
python tests/token_reference.py
python tests/broker_reference.py
python tests/compression_reference.py
python tests/retention_reference.py
python tests/maintenance_reference.py
python tests/timestamps_reference.py
python tests/developer_reference.py
# browser UI tests using mocked native IPC (not Windows E2E)
cd apps/desktop
npx playwright install chromium
npm run test:ui
```

CI runs the full reference list on Linux; see [`validation.yml`](.github/workflows/validation.yml).

The native tests run with `cargo test --workspace`; the new backup engine, the profile, application and settings code and the backup job are covered there.

The synthetic benchmark runs with `cargo run --release -p migrasoft-core --example repository_benchmark`.

## ⚠️ Limitations

- **Not validated on real hardware.** The engine and the wizard are covered by automated tests, but no end-to-end run on physical PCs and USB drives has been recorded yet. Do not rely on a Migrasoft backup as the only copy of important data.
- **Files in use need administrator rights.** Without them, a file another program holds open is skipped and listed. With them it is read from a Windows snapshot; this is tested with a real snapshot on the CI runner but not yet on other machines. The snapshot covers fixed NTFS drives only.
- **Programs are not moved.** Only their data is, and only when its folder can be told from the application's name; the rest are listed to install again. Microsoft Store applications are not covered.
- **Browser passwords stay behind.** Saved passwords and sign-ins in Chrome, Edge and similar browsers are locked to the Windows account on the old PC. Bookmarks, history and settings carry over.
- **Settings are the signed-in user's.** Other accounts' settings are not carried, and only some settings can be applied automatically.
- **Direct transfer is untested between real PCs.** It is tested over a local connection only, not yet across two machines or a real cable. The new PC shows a Windows Firewall prompt the first time it waits, which must be allowed for private networks. A transfer that stops part-way leaves the files already restored in place.
- **The old engine is still in the source.** The earlier repository-based code and its documents remain until the rework's last step removes them; the app no longer uses them.

## 📖 Documentation

- [Requirements](docs/01-requirements.md) and [architecture](docs/02-architecture.md)
- [Storage protocol](docs/03-storage-protocol.md) and [wire object contract](docs/08-wire-object-contract.md)
- [Applications and UX](docs/04-applications-ux.md)
- [Security, QA and release](docs/05-security-qa-release.md)
- [Windows lab](docs/07-windows-lab.md)
- [Implementation progress](PROGRESS.md), [phase tracker](docs/PHASE-TRACKER.md) and [session handoff](docs/SESSION-HANDOFF.md)
- [Validation register](qa/release-blockers.csv) and [changelog](CHANGELOG.md)

## 📄 License

Licensed under **Apache-2.0**; see [`LICENSE`](LICENSE). Third-party dependencies have their own licenses. Product name and trademark clearance remain outstanding.

## ❤️ Support

If Migrasoft is useful to you, you can support the work:

<div align="center">

[![Buy Me A Coffee](https://img.shields.io/badge/Buy%20Me%20A%20Coffee-FFDD00?style=for-the-badge&logo=buymeacoffee&logoColor=black)](https://buymeacoffee.com/russellbenzing)

</div>
