# 0.8.0 — Developer environment export workflows

Source implementation only. This is a bridge between vendor-created exports and the existing encrypted repository, not a live workload migration engine. No vendor processes are launched by Migrasoft, no imported code or archive contents are executed or extracted, and no application state is modified.

## Supported artifact categories (experimental)

| Category | Accepted export | Precondition and recovery |
|---|---|---|
| WSL | TAR or WSL 2 VHDX | Create a completed export using documented `wsl --export`; manually import a trusted export into a new distro with `wsl --import`. VHDX header check only. Do not use a running distro disk. |
| Docker | Image or volume TAR | Use Docker's supported image save or volume export workflow after quiescing state; restore images and volumes separately. No live disk, container state, Compose secrets or completeness guarantee. |
| VM | OVA | Use supported hypervisor export; import separately after compatibility and disk review. Hyper-V multi-file export is not supported by this adapter. |
| PostgreSQL | Custom-format dump (.dump/.backup) | Create an appropriate native logical dump; check `PGDMP` prefix, not the contents. Restore into a separate test database with compatible tools. |
| MySQL/MariaDB and others | Logical SQL dump (.sql) | Use database-specific consistent export; SQL remains opaque and must be reviewed before running. Do not use a raw live database directory. |
| SQLite | Completed SQLite backup file (.db/.sqlite/.sqlite3) | Create a standalone snapshot using the SQLite online backup API or VACUUM INTO; do not copy an active WAL database file alone. Header check only, no production integrity_check. |
| Git | Bundle (.bundle) | Use Git's supported bundle workflow; separately preserve worktrees, untracked files, LFS content and local configuration. Bundle v2/v3 header only; no native Git invocation in product. |
| Toolchains | JSON, text, TOML, lock, XML or YAML exports | Select explicitly exported package/version manifests (e.g. requirements.txt, Cargo.lock). No dependency resolution or package execution. |
| IDEs | JSON, XML, VS settings or ZIP export | Export preferences with vendor tools. Review secrets and executable preferences; no automatic merge. Existing VS Code adapter remains unchanged. |

References: [WSL](https://learn.microsoft.com/en-us/windows/wsl/basic-commands), [Docker Desktop](https://docs.docker.com/desktop/settings-and-maintenance/backup-and-restore/), [SQLite online backup](https://www.sqlite.org/backup.html), [Hyper-V](https://learn.microsoft.com/en-us/windows-server/virtualization/hyper-v/deploy/export-and-import-virtual-machines) (future multi-file adapter).

## Implementation contract

Select 1–8 files on trusted local storage, up to 16 GiB total. Preview streams each file and returns exact paths, type, size and SHA-256; repository-keyed BLAKE3 approval binds the repository root, ordered artifact records and canonical paths. User explicitly consents after reviewing. Capture re-reads each file, compares its type, size, digest and metadata with the approved description, and creates encrypted fixed-size deduplicated chunks. The source is never changed intentionally. The authenticated generation is only committed after all artifacts match. A rejected/failed capture can leave encrypted orphan chunks. Original paths are not in the archived developer record. Filenames and contents are sensitive and encrypted. A keyed approval is not proof that the files are safe or vendor-signed.

The generation includes `migrasoft-developer-v1.json` and the selected artifacts. It uses the existing manifest and export formats, no format bump. Inspection checks exact record shape, entry count/order, sizes, file BLAKE3 and SHA-256 and the applicable shallow header. Recovery uses the existing non-overwriting new-folder restore and SHA-256 readback; it does not launch a process or apply the data. Failure may leave plaintext review files; never use an untrusted destination. Existing generic restore also recovers opaque files; it does not execute them. A malicious or malformed archive can still pass shallow format checks; import only reviewed, trusted data in a disposable environment.

Limits: basename collisions, special paths, reparse points, hard links, and alternate streams are rejected (including Zone.Identifier on downloaded exports), not silently omitted. Ancestor races are not fully mitigated; only quiescent local paths are supported. No source ACL/attributes fidelity for these deliberately opaque artifact bundles. No multi-workload point-in-time consistency; users must coordinate exports. VSS, actual WSL/Docker/VM/database export/import, native functional verification, live IDE/toolchain restoration and automatic orchestration remain outstanding. No proof of Windows execution. See phase tracker and GA register.

## Validation

Rust tests authored for typed records and header/size constraints, stale approval, duplicates, malformed headers, archive portability, and non-overwriting stage. Browser mock test covers stale selection/consent. Independent Python checks use actual Git bundle creation/verification/clone and SQLite WAL-aware backup and integrity_check on disposable data, plus hash/approval models. These checks are not execution of the Rust adapters. Before release, run native Windows round trips against each documented vendor version, malicious fixtures, fault injection, resource tests and review-based restoration acceptance.
