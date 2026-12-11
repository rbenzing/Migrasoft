# Source-bound VSS runtime evidence

Collect the VSS build from the exact source using the non-elevated `scripts/windows-qa.ps1 -VssLabBuild` run and retain its sealed evidence directory. Preserve the source and dependency set before collecting evidence. If first-run dependency setup changes the lockfiles, collect a new build with that set already present. The VSS verifier uses the single successful VSS build gate and its two logged executable hashes.

Stage the built binaries in the disposable VM and collect one successful repository round trip and one controlled cleanup refusal using `docs/65-vss-native-acceptance.md` and `docs/66-vss-failure-cleanup.md`. Return both evidence folders to a checkout with the same source and dependencies, then run:

```powershell
python scripts/release-evidence.py check-vss-runtime --evidence qa/native-BUILD --roundtrip qa/vss-roundtrip --failure-cleanup qa/vss-fault
```

The checker rejects a changed sealed build log, different source or dependency set, mismatched wrapper or executable hashes, missing outcome markers, unexpected exit status, writer status discrepancies, and changed inventories. A successful result marks the synthetic-lab evidence ready for review. The record is locally collected and unsigned. It does not independently attest to execution or close a release gate. The checker has only been exercised with synthetic evidence records in this release.
