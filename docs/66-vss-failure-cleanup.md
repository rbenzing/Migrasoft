# VSS acceptance after a controlled capture refusal

The disposable lab's `--cleanup-failure-lab` requester mode reaches the fault only after VSS creates the snapshot, reports acceptable writer status, and the requester verifies the shadow path, file identity and synthetic contents. It refuses capture before starting the repository child. The shadow directory handle unwinds and the requester runs its existing abort, deletion, snapshot absence check and synthetic fixture cleanup. Exit code 10 is reserved for reaching the controlled refusal and completing those cleanup checks.

Build and stage the exact lab binaries as described in `docs/65-vss-native-acceptance.md`. Run the normal repository round trip and then run the separate controlled failure case in an elevated Windows PowerShell shell.

```powershell
.\run-repository-acceptance.ps1 -DisposableVm -DriveLetter E -TrustedBinaryDirectory C:\VssLab\trusted -EvidenceDirectory C:\VssLab\evidence -FailureCleanup
```

The failure case passes only with exit code 10, both expected requester messages, stable executable hashes and matching inventories. Its evidence records the selected mode and expected exit code. An early requester error, failed cleanup, timeout or changed inventory cannot qualify as a successful controlled refusal.

This case covers a deliberate pre-publication refusal in a synthetic VM fixture. Native execution, provider-specific failures, crash recovery and production authorization remain open.
