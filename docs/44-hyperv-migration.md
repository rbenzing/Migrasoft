# 0.10.13 — Restricted local Hyper-V migration

Requirements: APP-013/014/017/020, RES-016, SEC-024 (all partial). No new dependency or encrypted repository schema. The adapter deliberately uses inbox Windows PowerShell 5.1 and Microsoft's local Hyper-V module, not a shell command assembled from user input. Source is uncompiled; do not use with production VMs.

## Workflow

1. List local VM IDs, names and states through `Get-VM`. An authorized non-elevated Hyper-V Administrators account is required; no UAC auto-elevation or remote session. Windows Pro with Hyper-V enabled is required.
2. Explicitly select a powered-off disposable VM with a safe unique name. Confirm that it has no checkpoints, attached DVD media, pass-through disks or differencing disks. The fixed export script rechecks state/name, queries attached disks and VHD metadata, and invokes `Export-VM` into a newly created local directory. It does not start/stop the VM.
3. Review the export root: accept exactly one VM folder, a single GUID-named VMCX, one or more standalone VHDX files in the expected folder, optional VMRS/VMGS and empty directories. Reject unexpected layouts, unsafe path components, symlinks/reparse points, ordinary-file named streams and hard links on Windows. Limit 4,096 entries, 16 levels and 1 TiB logical file bytes. Hash each file with bounded streaming; digest the sorted relative-path/entry metadata and file digests with the `Migrasoft Hyper-V tree v1` domain separator. This verifies content, not the semantics of VMCX or VHDX. Retain the digest independently. On failure preserve staging for review.
4. Use the existing encrypted **folder backup** to capture the completed export root; verify the generation and use the existing archive or peer workflows. Repository filesystem limitations can still reject a VM export (e.g. unsupported sparse, stream or other metadata); do not bypass them. On the new PC, restore to a new review directory; compare its independently recomputed digest to the original digest. This adapter is not an application-consistent VSS capture.
5. With a trusted quiescent destination Hyper-V host, select a fresh local VM storage directory outside the source tree. The backend rehashes before executing. It rejects an existing VM name and uses `Import-VM -Copy -GenerateNewId` with explicit VM, disk, snapshot and smart-paging paths. It checks VHD metadata before import and observes new powered-off registration, disk path prefix, no attached media/checkpoints, prior VM inventory and unchanged source digest after import. It never calls Start-VM, unregisters or removes a VM. Existing IDs and unexpected inventory changes are errors, not triggers for automatic rollback.

## Security / limitations

Only explicitly trusted VM configurations, system PowerShell and Hyper-V service/module, trusted quiescent host and private local staging. Fixed script uses UTF-16LE `-EncodedCommand`, no profile, noninteractive mode and a fixed system module path. Operation values pass as environment data, not code; shell output and vendor client waiting are bounded. Service-side operations may continue after client timeout. No hostile VMCX parsing, sandbox, full handle-relative containment, filesystem reservation, source tree atomic snapshot, exact imported disk-data or switch configuration verification, live migration, saved-state restoration, full Hyper-V version/VM configuration compatibility, general checkpoints, virtual TPM or shielded VM migration. The service may apply configuration before a postflight check fails. Manual recovery and cleanup required; no automatic rollback. Do not import untrusted or concurrently modified trees. Existing backup repository limits are separate from adapter review limits.

## Native acceptance procedure (NOT RUN)

- On disposable Windows 11 Pro Hyper-V hosts A and B, use an authorized non-elevated account. Create a small standalone VHDX VM with a safe unique name and powered-off state, no ISO, checkpoints or external dependencies. Ensure sufficient space and private directories. Record VM inventory and disk configuration.
- On A set `MIGRASOFT_TEST_HV_ID` and `MIGRASOFT_TEST_HV_EXPORT` (new local directory), run `cargo test -p migrasoft-core hyperv_lab_export -- --ignored --nocapture`. Record digest, verify encrypted repository folder capture, export/import and dedicated-folder restore on B; retain the source digest independently.
- On B set `MIGRASOFT_TEST_HV_SOURCE`, `MIGRASOFT_TEST_HV_DEST` (new directory) and `MIGRASOFT_TEST_HV_SHA256`; run `cargo test -p migrasoft-core hyperv_lab_copy_import -- --ignored --nocapture`. Verify that source digest is unchanged, only one new ID appears, VM is off and VHD files reside under the expected new location. Check virtual hardware/switches and manually boot the disposable guest to validate its files and OS, then clean up manually.
- Negative cases: existing VM name, running VM, ISO/checkpoint/differencing disk, invalid GUID, modified hash, unknown file layout, linked file, unprivileged account and interrupted vendor process. Capture logs and prove no unexpected registration or overwrite. Validate normal and large repository limits separately. Do not promote this feature to verified without evidence.

## Vendor references

- https://learn.microsoft.com/en-us/powershell/module/hyper-v/get-vm
- https://learn.microsoft.com/en-us/powershell/module/hyper-v/export-vm
- https://learn.microsoft.com/en-us/powershell/module/hyper-v/import-vm
- https://learn.microsoft.com/en-us/windows-server/virtualization/hyper-v/deploy/export-and-import-virtual-machines
