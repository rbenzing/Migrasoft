# Migrasoft

<div align="center">

[![Rust](https://img.shields.io/badge/Rust-1.89%2B-CE422B?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Tauri](https://img.shields.io/badge/Tauri-2-24C8DB?style=for-the-badge&logo=tauri&logoColor=white)](https://tauri.app/)
[![License](https://img.shields.io/badge/License-Apache--2.0-blue?style=for-the-badge)](LICENSE)
[![Buy Me A Coffee](https://img.shields.io/badge/Buy%20Me%20A%20Coffee-FFDD00?style=for-the-badge&logo=buymeacoffee&logoColor=black)](https://buymeacoffee.com/russellbenzing)

**Encrypted, offline backup and migration for Windows 11 PCs**

🔐 **Encrypted repositories** • 🔁 **PC-to-PC transfer** • 🧭 **Selective recovery** • 🛡️ **NTFS-aware capture**

[Features](#-features) • [Screenshots](#-screenshots) • [Build](#-build) • [Use](#-use) • [Limitations](#-limitations) • [Documentation](#-documentation)

</div>

---

Migrasoft is a portable, GUI-only Windows 11 x64 application for moving users, files, settings and applications between PCs. It uses no cloud service, account or telemetry: data goes into encrypted repositories on local or external storage, or directly to another PC on the local network.

> **Pre-alpha. Not GA. Use test data only.** Version `1.0.0` will mean the scoped product code is complete. Most Windows-native features are implemented in source but not yet validated on real hardware. Implementation status is tracked in [PROGRESS.md](PROGRESS.md) and the [phase tracker](docs/PHASE-TRACKER.md).

## ✨ Features

- **🔐 Encrypted repositories** — password-encrypted repositories with an optional offline recovery key; deduplicated 4 MiB chunks with adaptive Zstandard compression; full verification of every generation; portable `.migra` export and import.
- **📁 Folder and personal backup** — back up trusted folders or the eight Windows known folders as full or NTFS incremental generations, including from temporary VSS snapshots across multiple volumes.
- **🧭 Recovery** — restore to a new folder; preview and resume selective recovery with an authenticated journal; recover several generations step by step; experimental restricted merge into the current user profile.
- **🛡️ NTFS metadata** — timestamps, basic attributes, named data streams, compression, sparse files, complete hard-link groups and supported owner/group/DACL descriptors, with restricted protected restore.
- **🔁 Peer transfer** — one-time private invitation and TLS 1.3 archive transfer on an approved local IPv4 interface.
- **⚙️ Settings and applications** — review 281 Windows settings on the destination, capture 41 preferences and restore up to 29; application inventory, a VS Code adapter, and MSI trust review with interactive installation.
- **🧑‍💻 Developer migration** — Git bundles, Docker images, WSL distributions, Hyper-V VMs, SQLite databases and explicitly selected developer export bundles.
- **♻️ Repository maintenance** — retention and reactivation, retired-generation export and purge, orphan cleanup, donor-based repair and repository-wide audit.

## 📸 Screenshots

<div align="center">

<a href="docs/screenshots/home-light.png"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/home-dark.png"><img src="docs/screenshots/home-light.png" alt="Home: a four-step path for moving to a new PC, with the repository state in the header" width="720"></picture></a>

**One task at a time** — a sidebar of tasks, a four-step path for moving to a new PC, and the repository's lock state always in view. Nothing scrolls the window: every task fits it.

</div>

<table>
<tr>
<td width="50%" valign="top">

<a href="docs/screenshots/backup-light.png"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/backup-dark.png"><img src="docs/screenshots/backup-light.png" alt="Back up: a folder, the open repository and the committed result in the status bar" width="440"></picture></a>

**Back up** — save a folder as a new verified generation; the result always appears in the status bar, next to what you just did.

</td>
<td width="50%" valign="top">

<a href="docs/screenshots/recovery-light.png"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/recovery-dark.png"><img src="docs/screenshots/recovery-light.png" alt="Restore: choose a generation, preview a selective recovery and approve the exact plan" width="440"></picture></a>

**Recover** — pick a generation, then restore it whole or preview a selective recovery and approve the exact plan before anything is written.

</td>
</tr>
<tr>
<td width="50%" valign="top">

<a href="docs/screenshots/settings-light.png"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/settings-dark.png"><img src="docs/screenshots/settings-light.png" alt="Windows settings coverage review for the selected backup" width="440"></picture></a>

**Review settings** — see which Windows settings a backup captured, which can be restored and which need another workflow.

</td>
<td width="50%" valign="top">

<a href="docs/screenshots/peer-light.png"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/peer-dark.png"><img src="docs/screenshots/peer-light.png" alt="Peer transfer: receive an encrypted archive from a sender on the local network" width="440"></picture></a>

**Transfer directly** — send an encrypted archive from one PC to another over a private, one-time invitation.

</td>
</tr>
</table>

<sub>The pictures are the real application window at its default size (1280×800) with mocked native commands and sample data, in your system's light or dark theme; no backup, restore or transfer is performed. Each links to the full-size image. Regenerate them with `npm run screenshots` in `apps/desktop`.</sub>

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
git tag v0.10.72
git push origin v0.10.72
```

The workflow then:

- rejects a tag that differs from the workspace version;
- runs the full validation workflow;
- builds the NSIS installer `Migrasoft_<version>_x64-setup.exe`;
- publishes it with `SHA256SUMS.txt` and two CycloneDX SBOMs (`*.cdx.json`: the Rust crates and the frontend packages that ship in the installer), using the changelog section as the release notes.

Versions before `1.0.0`, and any with a suffix such as `-rc.1`, are marked as pre-releases. The installer is unsigned.

To test the pipeline without publishing anything, run the **Release** workflow by hand from the repository's Actions tab, on any branch. It validates, builds the installer and SBOMs and writes the checksums, then uploads them as a `release-preview` artifact for download instead of creating a release.

## 🚀 Use

Run Migrasoft only in a disposable Windows VM with synthetic files. A first session:

1. Create a folder with a few test documents, Unicode names, subdirectories and an empty file.
2. Create a new repository outside that folder and back the folder up.
3. Edit, add and remove some files, then back up again.
4. List and verify both generations, and restore each to its own newly created directory.
5. Export the newer generation, import it into a third new repository, and verify it.
6. Compare the restored data with the test fixtures.

Run the native tests before opening the desktop app. See the [two-PC archive transfer plan](docs/10-peer-archive-alpha.md) and the [Windows lab guide](docs/07-windows-lab.md) for broader physical tests.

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

The screenshot harness captures light and dark evidence. After human review, generate and commit reference snapshots using `MIGRASOFT_COMPARE_VISUAL=1` and Playwright's update-snapshots flag, then enable comparison. Do not treat newly generated baselines as passed regression tests.

The synthetic benchmark runs with `cargo run --release -p migrasoft-core --example repository_benchmark`.

## ⚠️ Limitations

- **Test data only.** Use a disposable Windows VM and synthetic files, not real profile backups. Never use Migrasoft's outputs as the only copy of important data.
- **Not yet supported:** integrated VSS capture, handle-relative Windows path security, full NTFS metadata fidelity, general live application consistency, production crypto review, verified physical peer transport, automatic discovery and unattended resume, general profile reconstruction, full settings restore, general app reconstruction, permanent deletion of retired generations, arbitrary repository repair, and general rollback.
- **Unverified features:** the experimental MPA2 resume, matching-copy repair and restricted current-user merge are not suitable for important data. Source consistency checks are best-effort, not snapshots.
- **Failure leftovers:**
  - A failed backup can leave orphaned encrypted chunks.
  - A failed restore leaves an incomplete folder.
  - A failed import leaves a new, unusable folder without a header.
  - A failed export can leave a truncated file.
- **Repository lock:** the persistent `writer.lock` marker must stay in place. Legacy or incomplete markers fail closed; investigate them offline without deleting or bypassing an active lock.
- **Storage:** use only trusted local directories that are not subject to concurrent or malicious changes. SMB, USB4 and external-drive durability are not validated.

For details, see [journaled recovery](docs/11-journaled-recovery-alpha.md), including plaintext staging and local NTFS restrictions; the [peer protocol](docs/10-peer-archive-alpha.md) and its trust and filesystem constraints; the [local repository](docs/09-local-repository-alpha.md); and the [validation register](qa/release-blockers.csv).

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
