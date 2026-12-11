# VSS synthetic fixture provenance

The isolated Windows SDK requester creates its synthetic fixture under the volume GUID root on local fixed NTFS. It retains the live fixture directory handle with delete sharing denied and records the NTFS file ID. After snapshot creation it checks the snapshot ID, set ID, provider ID, original volume, set size and created state. It accepts only the numbered shadow-device namespace already supported by the Rust fixture reader.

The requester opens the shadow fixture directory without following a final reparse point. It checks the resolved NT device path and requires the shadow directory file ID to match the live fixture. It retains the shadow handle through point-in-time checks and optional repository capture, then repeats the VSS properties and handle checks. It closes the shadow handle before aborting and deleting the set. Failures use the existing cleanup path and return a failing lab result.

## Native acceptance

Build with `labs/vss/build.ps1` in a disposable Windows 11 x64 VM with the SDK. Run the isolated requester in synthetic mode on a fixed NTFS test volume, then use `labs/vss/build-repository-lab.ps1` and run repository mode. Confirm the original file contents, absence of the later live file, stable snapshot properties, matching NTFS file IDs and absence of the snapshot from inventory after exit. In a test build, inject a changed provider ID, incorrect device path, or mismatching file ID at the corresponding check and confirm capture fails and cleanup runs. Validate NT device name and file ID behavior with the native provider before relying on this lab increment.

Requirement and release gate coverage is limited to the VSS synthetic fixture path. Production operation authorization, arbitrary tree capture, writer-component recovery and native acceptance remain open.
