# Limited-token access to the VSS fixture

The disposable Windows 11 requester has separate allow and deny modes for the same two-file synthetic tree. It requires a full UAC split token and obtains the same user's linked limited token. It removes the linked token's privileges except ordinary traversal, creates a thread impersonation token and scopes it to opening, listing and reading the fixed shadow fixture. It checks the resolved shadow path and preserved NTFS file ID on opened handles. All shadow handles close before the requester reverts and runs the remaining writer and cleanup checks.

The allow mode requires both files to open and match their known content. The deny mode gives the nested file an administrators-and-system-only DACL before the snapshot. It requires the root and nested directories and ordinary file to open under the limited token, then accepts only access denied at the protected file. The requester reads neither file in that denial case. Both modes abort the synthetic VSS operation and verify cleanup. They do not create a repository or launch the repository child.

The linked token is a test stand-in. Production still needs a pinned requesting client's token and a connection between that identity, approval, shadow handles and durable repository publication. Native execution must establish whether the provider exposes the shadow device to the limited token. A failure to open the device, a directory or the ordinary file cannot qualify as the controlled protected-file denial.

## Native acceptance

Build and stage the exact binaries and record sealed build evidence using [65-vss-native-acceptance.md](65-vss-native-acceptance.md) and [73-vss-runtime-evidence-check.md](73-vss-runtime-evidence-check.md). From an elevated same-account UAC shell in a disposable Windows 11 x64 VM, run both scenarios on the dedicated fixed NTFS volume.

```powershell
.\run-repository-acceptance.ps1 -DisposableVm -DriveLetter E -TrustedBinaryDirectory C:\VssLab\trusted -EvidenceDirectory C:\VssLab\evidence -CallerAccess Allow
.\run-repository-acceptance.ps1 -DisposableVm -DriveLetter E -TrustedBinaryDirectory C:\VssLab\trusted -EvidenceDirectory C:\VssLab\evidence -CallerAccess Deny
```

Keep the result directories distinct. Add both to the source-bound evidence check alongside the existing round trip and cleanup-refusal runs.

```powershell
python scripts/release-evidence.py check-vss-runtime --evidence qa/native-BUILD --roundtrip qa/vss-roundtrip --failure-cleanup qa/vss-fault --caller-access qa/vss-allow --caller-denial qa/vss-deny
```

The evidence check requires the appropriate access outcome and ordered writer checkpoints, consistent hashes, clean stderr and unchanged snapshot and fixture inventories. Both caller-access runs remain pending.
