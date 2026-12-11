# VSS repository lab acceptance evidence

Build the two lab executables from the exact release source in a non-elevated Windows 11 x64 MSVC developer shell using `labs/vss/build-repository-lab.ps1`. Preserve its output, including both SHA-256 hashes. In a disposable VM place the reviewed executables together in a trusted administrator-only directory. Run a trusted copy of the acceptance script from an elevated Windows PowerShell shell. Set the drive letter to a dedicated fixed NTFS test volume and choose an existing evidence directory.

```powershell
.\run-repository-acceptance.ps1 -DisposableVm -DriveLetter E -TrustedBinaryDirectory C:\VssLab\trusted -EvidenceDirectory C:\VssLab\evidence
```

The runner invokes the existing synthetic repository requester. A unique results folder contains requester standard output and error and `result.json` with timestamps, Windows build, process outcome, executable hashes and the before-and-after inventories. Compare the executable hashes to the build output. A zero exit code, unchanged executable hashes and identical inventories are required to pass. Keep the VM idle so unrelated snapshot or fixture changes do not invalidate the comparison.

A timeout reports the requester PID and records a failing result. The requester may still be running and the final inventory is diagnostic only in that case. Review the logs and remaining inventory in the disposable VM before retrying. The wrapper leaves artifact and snapshot cleanup to the requester.

This records the scope already covered by the synthetic repository lab, including writer checks, point-in-time content, encrypted repository round trip and cleanup. It does not exercise the operation-specific approval lab, production capture, or native release certification. No Windows execution result exists for this increment.
