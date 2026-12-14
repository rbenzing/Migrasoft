//! Restricted, explicit local Hyper-V export and copy import. No VM startup,
//! automatic elevation, remote host, arbitrary scripts or destructive cleanup.
//! Requires a trusted local Hyper-V installation, VM and quiescent staging.
use crate::{
    adapter::valid_component,
    repository::{checked_meta, existing_dir},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Read},
    path::Path,
};
const MAX_ENTRIES: usize = 4096;
const MAX_BYTES: u64 = 1024 * 1024 * 1024 * 1024;
fn bad(s: &str) -> io::Error {
    io::Error::other(s)
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Vm {
    pub id: String,
    pub name: String,
    pub state: String,
}
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Review {
    pub sha256: String,
    pub files: usize,
    pub bytes: u64,
    pub config: String,
    pub id: String,
}
#[derive(Debug, Serialize)]
pub struct ExportReport {
    pub directory: String,
    pub review: Review,
}
#[derive(Debug, Serialize)]
pub struct ImportReport {
    pub id: String,
    pub name: String,
    pub directory: String,
    pub source_sha256: String,
    pub state: String,
}
pub fn valid_id(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_digit() || (b'a'..=b'f').contains(&b)
            }
        })
        && s != "00000000-0000-0000-0000-000000000000"
}
fn ordinary(path: &Path) -> io::Result<()> {
    if !path.is_absolute()||path.components().any(|c|matches!(c,std::path::Component::ParentDir|std::path::Component::CurDir)||matches!(c,std::path::Component::Normal(n) if !n.to_str().is_some_and(|s|valid_component(s)&&!s.contains('[')&&!s.contains(']')))){return Err(bad("Ordinary absolute local path required"));}
    #[cfg(windows)]
    if !path.to_str().is_some_and(migrasoft_winfs::local_drive) {
        return Err(bad("Local drive required"));
    }
    Ok(())
}
#[derive(Serialize)]
struct Entry {
    directory: bool,
    size: u64,
    sha256: String,
}
fn file_hash(p: &Path, size: u64) -> io::Result<String> {
    #[cfg(windows)]
    let mut f = {
        let f = migrasoft_winfs::open_content(p)?;
        let (id, streams) = migrasoft_winfs::inspect(&f)?;
        if id.links != 1
            || streams
                .iter()
                .any(|s| !s.name.eq_ignore_ascii_case("::$DATA"))
        {
            return Err(bad("Linked files or named streams are unsupported"));
        }
        f
    };
    #[cfg(not(windows))]
    let mut f = fs::File::open(p)?;
    let before = f.metadata()?;
    if !before.is_file() || before.len() != size {
        return Err(bad("Export file changed"));
    }
    let mut h = Sha256::new();
    let mut left = size;
    let mut buf = [0u8; 128 * 1024];
    while left > 0 {
        let n = left.min(buf.len() as u64) as usize;
        f.read_exact(&mut buf[..n])?;
        h.update(&buf[..n]);
        left -= n as u64;
    }
    let after = f.metadata()?;
    if f.read(&mut [0])? != 0 || after.len() != size || after.modified()? != before.modified()? {
        return Err(bad("Export file changed during review"));
    }
    Ok(hex::encode(h.finalize()))
}
/// Hash a bounded quiescent export tree, including directory names and empty files.
/// Only the ordinary one-VM export layout with a VMCX and standalone VHDX is accepted.
/// Digest is over canonical sorted JSON, not just the VMCX. This is not a VMCX parser.
pub fn review(root: &Path) -> io::Result<Review> {
    ordinary(root)?;
    existing_dir(root)?;
    let mut stack = vec![(root.to_path_buf(), String::new(), 0usize)];
    let mut entries = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut config = None;
    let mut disks = 0usize;
    let mut bytes = 0u64;
    let mut files = 0usize;
    while let Some((dir, prefix, depth)) = stack.pop() {
        for child in fs::read_dir(&dir)? {
            let child = child?;
            let name = child
                .file_name()
                .into_string()
                .map_err(|_| bad("Non-Unicode export path"))?;
            if !valid_component(&name)
                || name.contains('[')
                || name.contains(']')
                || depth >= 16
                || entries.len() >= MAX_ENTRIES
            {
                return Err(bad("Export tree path or entry limit exceeded"));
            }
            let relative = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            if !seen.insert(relative.to_uppercase()) {
                return Err(bad("Case-colliding export paths"));
            }
            let p = child.path();
            let m = checked_meta(&p)?;
            if m.is_dir() {
                entries.insert(
                    relative.clone(),
                    Entry {
                        directory: true,
                        size: 0,
                        sha256: String::new(),
                    },
                );
                stack.push((p, relative, depth + 1));
                continue;
            }
            if !m.is_file() {
                return Err(bad("Unsupported export entry"));
            }
            let parts: Vec<_> = relative.split('/').collect();
            if parts.len() != 3 {
                return Err(bad("Unexpected Hyper-V export file layout"));
            }
            let ext = p
                .extension()
                .and_then(|x| x.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            match ext.as_str() {
                "vmcx" if parts[1].eq_ignore_ascii_case("Virtual Machines") => {
                    let id = p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if !valid_id(&id)
                        || m.len() == 0
                        || config.replace((relative.clone(), id)).is_some()
                    {
                        return Err(bad("Exactly one valid VM configuration required"));
                    }
                }
                "vhdx" if parts[1].eq_ignore_ascii_case("Virtual Hard Disks") => {
                    if m.len() == 0 {
                        return Err(bad("Empty VHDX"));
                    }
                    disks += 1;
                }
                "vmrs" | "vmgs" if parts[1].eq_ignore_ascii_case("Virtual Machines") => {}
                _ => {
                    return Err(bad(
                        "Unsupported Hyper-V export file; checkpoints and other layouts are not supported",
                    ));
                }
            }
            bytes = bytes
                .checked_add(m.len())
                .filter(|v| *v <= MAX_BYTES)
                .ok_or_else(|| bad("Export exceeds 1 TiB review limit"))?;
            files += 1;
            let sha256 = file_hash(&p, m.len())?;
            entries.insert(
                relative,
                Entry {
                    directory: false,
                    size: m.len(),
                    sha256,
                },
            );
        }
    }
    let (config, id) = config.ok_or_else(|| bad("Missing VMCX"))?;
    if disks == 0 {
        return Err(bad("Missing VHDX"));
    }
    let vm_root = config
        .split('/')
        .next()
        .ok_or_else(|| bad("Missing VM folder"))?;
    if entries.keys().any(|k| k.split('/').next() != Some(vm_root)) {
        return Err(bad("More than one VM export root"));
    }
    // Stable digest across computers; no absolute paths or timestamps.
    let encoded = serde_json::to_vec(&entries).map_err(|_| bad("Cannot encode export review"))?;
    let mut h = Sha256::new();
    h.update(b"Migrasoft Hyper-V tree v1\0");
    h.update(encoded);
    Ok(Review {
        sha256: hex::encode(h.finalize()),
        files,
        bytes,
        config,
        id,
    })
}
#[cfg(windows)]
mod native {
    use super::*;
    use crate::repository::check_ancestors;
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use std::{
        os::windows::process::CommandExt,
        process::{Command, Stdio},
        time::{Duration, Instant},
    };
    const PREFIX: &str = r#"
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$WarningPreference = 'SilentlyContinue'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)
Import-Module -Name (Join-Path $env:MIGRASOFT_HV_SYSTEM 'WindowsPowerShell\v1.0\Modules\Hyper-V\Hyper-V.psd1') -ErrorAction Stop
"#;
    const LIST: &str = r#"
$items = @(Hyper-V\Get-VM | ForEach-Object { [pscustomobject]@{id=$_.Id.ToString().ToLowerInvariant();name=$_.Name;state=$_.State.ToString()} })
ConvertTo-Json -InputObject $items -Compress
"#;
    const EXPORT: &str = r#"
$vm = Hyper-V\Get-VM -Id ([guid]$env:MIGRASOFT_HV_ID)
if ($vm.State.ToString() -ne 'Off' -or $vm.Name -cne $env:MIGRASOFT_HV_NAME) { throw 'VM changed or not off' }
if (@(Hyper-V\Get-VMSnapshot -VM $vm).Count -ne 0) { throw 'Checkpoints unsupported' }
if (@(Hyper-V\Get-VMDvdDrive -VM $vm | Where-Object { $_.Path }).Count -ne 0) { throw 'Attached DVD media unsupported' }
$disks = @(Hyper-V\Get-VMHardDiskDrive -VM $vm)
if ($disks.Count -eq 0) { throw 'Missing disks' }
foreach ($disk in $disks) {
 if (-not $disk.Path -or $disk.Path -notmatch '^[A-Za-z]:\\' -or [IO.Path]::GetExtension($disk.Path) -ine '.vhdx') { throw 'Standalone local VHDX required' }
 $vhd = Hyper-V\Get-VHD -Path $disk.Path
 if ($vhd.ParentPath -or $vhd.VhdType.ToString() -eq 'Differencing') { throw 'Differencing disks unsupported' }
}
Hyper-V\Export-VM -VM $vm -Path $env:MIGRASOFT_HV_DEST
$after = Hyper-V\Get-VM -Id $vm.Id
if ($after.State.ToString() -ne 'Off' -or $after.Name -cne $vm.Name) { throw 'VM changed during export' }
"#;
    const IMPORT: &str = r#"
$source = Split-Path (Split-Path $env:MIGRASOFT_HV_CONFIG -Parent) -Parent
foreach ($disk in @(Get-ChildItem -LiteralPath (Join-Path $source 'Virtual Hard Disks') -File)) {
 $vhd = Hyper-V\Get-VHD -Path $disk.FullName
 if ($vhd.ParentPath -or $vhd.VhdType.ToString() -eq 'Differencing') { throw 'Differencing disks unsupported' }
}
$vm = Hyper-V\Import-VM -Path $env:MIGRASOFT_HV_CONFIG -Copy -GenerateNewId -VirtualMachinePath $env:MIGRASOFT_HV_DEST -VhdDestinationPath $env:MIGRASOFT_HV_DEST -SnapshotFilePath $env:MIGRASOFT_HV_DEST -SmartPagingFilePath $env:MIGRASOFT_HV_DEST
if ($vm.State.ToString() -ne 'Off') { throw 'Unexpected VM state' }
$dest = [IO.Path]::GetFullPath($env:MIGRASOFT_HV_DEST).TrimEnd('\') + '\'
$drives = @(Hyper-V\Get-VMHardDiskDrive -VM $vm)
if ($drives.Count -eq 0) { throw 'Missing imported disks' }
foreach ($disk in $drives) {
 if (-not $disk.Path -or -not ([IO.Path]::GetFullPath($disk.Path).StartsWith($dest,[StringComparison]::OrdinalIgnoreCase))) { throw 'Imported disk outside destination' }
}
if (@(Hyper-V\Get-VMSnapshot -VM $vm).Count -ne 0 -or @(Hyper-V\Get-VMDvdDrive -VM $vm | Where-Object { $_.Path }).Count -ne 0) { throw 'Unexpected imported dependencies' }
ConvertTo-Json -InputObject ([pscustomobject]@{id=$vm.Id.ToString().ToLowerInvariant();name=$vm.Name;state=$vm.State.ToString()}) -Compress
"#;
    fn vendor(script: &str, params: &[(&str, &str)], limit: Duration) -> io::Result<Vec<u8>> {
        if migrasoft_winfs::inspect_current_token()?.elevated {
            return Err(bad(
                "Use an authorized non-elevated Hyper-V Administrators account; no automatic elevation",
            ));
        }
        let exe = migrasoft_winfs::powershell_executable()?;
        let sys = exe
            .parent()
            .and_then(Path::parent)
            .and_then(Path::parent)
            .ok_or_else(|| bad("System path unavailable"))?;
        let module_path = sys.join(r"WindowsPowerShell\v1.0\Modules");
        let encoded = STANDARD.encode(
            format!("{PREFIX}\n{script}")
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>(),
        );
        let mut cmd = Command::new(&exe);
        for (k, _) in std::env::vars_os() {
            let kstr = k.to_string_lossy().to_ascii_uppercase();
            if kstr.starts_with("MIGRASOFT_HV_")
                || kstr.starts_with("PSMODULE")
                || kstr.starts_with("COR_")
                || kstr.starts_with("CORECLR_")
            {
                cmd.env_remove(k);
            }
        }
        cmd.current_dir(sys)
            .env("MIGRASOFT_HV_SYSTEM", sys)
            .env("PSModulePath", module_path)
            .env("PATH", sys)
            .envs(params.iter().copied())
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-EncodedCommand",
                &encoded,
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .creation_flags(0x08000000);
        let mut child = cmd.spawn()?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| bad("Missing vendor output pipe"))?;
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let mut b = Vec::new();
            let r = stdout.take(1024 * 1024 + 1).read_to_end(&mut b).map(|_| b);
            let _ = tx.send(r);
        });
        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(s)) if s.success() => break,
                Ok(Some(_)) => {
                    return Err(bad(
                        "Hyper-V operation failed; inspect retained files and registrations manually",
                    ));
                }
                Ok(None) => {}
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(e);
                }
            }
            if start.elapsed() >= limit {
                let _ = child.kill();
                let _ = child.wait();
                return Err(bad(
                    "Hyper-V client timed out; service operation may continue. Inspect manually",
                ));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let b = rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| bad("Vendor output did not close"))??;
        if b.len() > 1024 * 1024 {
            return Err(bad("Vendor output limit exceeded"));
        }
        Ok(b)
    }
    pub fn list() -> io::Result<Vec<Vm>> {
        let b = vendor(LIST, &[], Duration::from_secs(60))?;
        let out: Vec<Vm> =
            serde_json::from_slice(&b).map_err(|_| bad("Invalid Hyper-V inventory"))?;
        let mut ids = BTreeSet::new();
        if out.len() > 1024
            || out.iter().any(|v| {
                !valid_id(&v.id)
                    || !ids.insert(&v.id)
                    || v.name.is_empty()
                    || v.name.len() > 1024
                    || v.name.chars().any(char::is_control)
            })
        {
            return Err(bad("Invalid or oversized Hyper-V inventory"));
        }
        Ok(out)
    }
    fn fresh(p: &Path) -> io::Result<()> {
        ordinary(p)?;
        existing_dir(
            p.parent()
                .ok_or_else(|| bad("Destination parent required"))?,
        )?;
        fs::create_dir(p)?;
        check_ancestors(p)?;
        Ok(())
    }
    fn path_text(p: &Path) -> io::Result<&str> {
        p.to_str().ok_or_else(|| bad("Unicode path required"))
    }
    pub fn export(id: &str, dest: &Path, approved: bool) -> io::Result<ExportReport> {
        if !approved || !valid_id(id) {
            return Err(bad("Explicit approval and canonical VM ID required"));
        }
        let vm = list()?
            .into_iter()
            .find(|v| {
                v.id == id
                    && v.state == "Off"
                    && valid_component(&v.name)
                    && !v.name.contains('[')
                    && !v.name.contains(']')
            })
            .ok_or_else(|| bad("Select an observed powered-off VM with a safe name"))?;
        fresh(dest)?;
        vendor(
            EXPORT,
            &[
                ("MIGRASOFT_HV_ID", id),
                ("MIGRASOFT_HV_NAME", &vm.name),
                ("MIGRASOFT_HV_DEST", path_text(dest)?),
            ],
            Duration::from_secs(4 * 60 * 60),
        )?;
        let reviewed = review(dest)?;
        if reviewed.id != id {
            return Err(bad("Export configuration ID mismatch"));
        }
        Ok(ExportReport {
            directory: path_text(dest)?.into(),
            review: reviewed,
        })
    }
    pub fn import(
        source: &Path,
        dest: &Path,
        expected: &str,
        approved: bool,
    ) -> io::Result<ImportReport> {
        if !approved || !crate::install_plan::valid_sha(expected) {
            return Err(bad(
                "Explicit approval and independently reviewed export digest required",
            ));
        }
        let reviewed = review(source)?;
        if reviewed.sha256 != expected {
            return Err(bad("Export tree digest mismatch"));
        }
        ordinary(dest)?;
        let src = fs::canonicalize(source)?.to_string_lossy().to_uppercase();
        let parent = existing_dir(
            dest.parent()
                .ok_or_else(|| bad("Destination parent required"))?,
        )?
        .to_string_lossy()
        .to_uppercase();
        if parent.starts_with(&src) {
            return Err(bad("Destination must be outside the export tree"));
        }
        let before = list()?;
        let name = reviewed
            .config
            .split('/')
            .next()
            .ok_or_else(|| bad("Missing export name"))?;
        if before.iter().any(|v| v.name.eq_ignore_ascii_case(name)) {
            return Err(bad("VM name already exists"));
        }
        let config = source.join(reviewed.config.replace('/', "\\"));
        fresh(dest)?;
        // Trusted quiescent tree and host are required; Hyper-V opens referenced files by path.
        let result = vendor(
            IMPORT,
            &[
                ("MIGRASOFT_HV_CONFIG", path_text(&config)?),
                ("MIGRASOFT_HV_DEST", path_text(dest)?),
            ],
            Duration::from_secs(4 * 60 * 60),
        )?;
        let vm: Vm = serde_json::from_slice(&result)
            .map_err(|_| bad("Unexpected import output; inspect host manually"))?;
        let after = list()?;
        if !valid_id(&vm.id)
            || vm.id == reviewed.id
            || vm.state != "Off"
            || vm.name != name
            || before.iter().any(|v| v.id == vm.id)
            || after.len() != before.len() + 1
            || !before.iter().all(|v| after.contains(v))
            || !after.contains(&vm)
            || review(source)? != reviewed
        {
            return Err(bad(
                "Unexpected registration or source change; inspect manually, no automatic cleanup",
            ));
        }
        Ok(ImportReport {
            id: vm.id,
            name: vm.name,
            directory: path_text(dest)?.into(),
            source_sha256: reviewed.sha256,
            state: vm.state,
        })
    }
}
#[cfg(windows)]
pub use native::{export, import, list};
#[cfg(not(windows))]
pub fn list() -> io::Result<Vec<Vm>> {
    Err(bad("Windows Hyper-V required"))
}
#[cfg(not(windows))]
pub fn export(_: &str, _: &Path, _: bool) -> io::Result<ExportReport> {
    Err(bad("Windows Hyper-V required"))
}
#[cfg(not(windows))]
pub fn import(_: &Path, _: &Path, _: &str, _: bool) -> io::Result<ImportReport> {
    Err(bad("Windows Hyper-V required"))
}
#[cfg(test)]
mod tests {
    use super::*;
    const ID: &str = "12345678-abcd-1234-abcd-123456789abc";
    fn fixture() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(t.path().join("Demo/Virtual Machines")).unwrap();
        fs::create_dir_all(t.path().join("Demo/Virtual Hard Disks")).unwrap();
        fs::write(
            t.path().join(format!("Demo/Virtual Machines/{ID}.vmcx")),
            b"config",
        )
        .unwrap();
        fs::write(t.path().join("Demo/Virtual Hard Disks/disk.vhdx"), b"disk").unwrap();
        t
    }
    #[test]
    fn canonical_id() {
        assert!(valid_id(ID));
        for s in [
            "",
            "-Id",
            "00000000-0000-0000-0000-000000000000",
            "12345678-ABCD-1234-abcd-123456789abc",
        ] {
            assert!(!valid_id(s));
        }
    }
    #[test]
    fn tree_digest_binds_contents_and_paths() {
        let t = fixture();
        let a = review(t.path()).unwrap();
        assert_eq!(a.id, ID);
        assert_eq!(a.files, 2);
        assert_eq!(a.bytes, 10);
        assert_eq!(
            a.sha256,
            "acd769dcf4d71d0bcf2068b37ea2941510542aa946a5fb707f98ad5fbf450663"
        );
        assert_eq!(a, review(t.path()).unwrap());
        fs::write(t.path().join("Demo/Virtual Hard Disks/disk.vhdx"), b"new!").unwrap();
        assert_ne!(a.sha256, review(t.path()).unwrap().sha256);
    }
    #[test]
    fn rejects_checkpoint_and_second_vm() {
        let t = fixture();
        fs::write(t.path().join("Demo/Virtual Hard Disks/delta.avhdx"), b"x").unwrap();
        assert!(review(t.path()).is_err());
        fs::remove_file(t.path().join("Demo/Virtual Hard Disks/delta.avhdx")).unwrap();
        fs::create_dir(t.path().join("Extra")).unwrap();
        assert!(review(t.path()).is_err());
    }
    #[test]
    fn rejects_missing_disk() {
        let t = fixture();
        fs::remove_file(t.path().join("Demo/Virtual Hard Disks/disk.vhdx")).unwrap();
        assert!(review(t.path()).is_err());
    }
    #[cfg(not(windows))]
    #[test]
    fn vendor_unavailable() {
        assert!(list().is_err());
        assert!(export(ID, Path::new("x"), true).is_err());
        assert!(import(Path::new("x"), Path::new("y"), &"a".repeat(64), true).is_err());
    }
}
#[cfg(all(test, windows))]
mod native_acceptance {
    use super::*;
    #[test]
    #[ignore = "Requires an authorized non-elevated account, Hyper-V, and a disposable powered-off VM"]
    fn hyperv_lab_export() {
        let id = std::env::var("MIGRASOFT_TEST_HV_ID").expect("explicit fixture VM GUID");
        let dest = std::env::var("MIGRASOFT_TEST_HV_EXPORT")
            .expect("new protected local export directory");
        let result = export(&id, Path::new(&dest), true).unwrap();
        assert_eq!(result.review.id, id);
        assert_eq!(review(Path::new(&dest)).unwrap(), result.review);
        println!("Export tree SHA-256: {}", result.review.sha256);
    }
    #[test]
    #[ignore = "Requires trusted fixture from another host, a fresh local destination, and explicit digest; creates a real VM"]
    fn hyperv_lab_copy_import() {
        let source =
            std::env::var("MIGRASOFT_TEST_HV_SOURCE").expect("trusted fixture export root");
        let dest =
            std::env::var("MIGRASOFT_TEST_HV_DEST").expect("new protected local VM directory");
        let digest = std::env::var("MIGRASOFT_TEST_HV_SHA256")
            .expect("source digest retained independently");
        let result = import(Path::new(&source), Path::new(&dest), &digest, true).unwrap();
        assert_eq!(result.state, "Off");
        assert_ne!(result.id, review(Path::new(&source)).unwrap().id);
        println!("New registered VM: {}", result.id);
    }
}
