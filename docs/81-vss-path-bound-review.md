# VSS broker path review lab

The opt-in path review joins the non-elevated source and repository checks with the pinned, same-account UAC transport. It creates a new synthetic source and an empty encrypted repository below two caller-selected test directories on separate local NTFS volumes. The caller checks source access, authenticates the repository and binds its header, publication directory identities and the source census to a fresh challenge. The disposable password stays in the caller.

Path review uses broker operation 4. The request contains the existing 64-byte challenge and scope binding, followed by a 1,030-byte frame. The frame has three little-endian 16-bit values for source byte length, repository byte length and entry count, followed by two 512-byte zero-padded UTF-8 slots. The worker validates the size fields, padding, path form and display bounds. It escapes display text and inserts the caller's claims into a fixed dialog with No selected. The reply echoes both frames exactly and returns the Yes or No decision under the existing peer continuity checks. No grants or handles pass between the endpoints.

On Yes, the caller revalidates the approved scope and expiry, takes a temporary writer lease and repeats the repository, source access and caller checks while the lock is held. The lab drops the lease and checks that the repository is empty. No or Cancel returns without creating a writer-lock marker. Both outcomes remove the disposable directories. Only the non-elevated caller opens the selected files or repository.

The elevated worker treats the paths as display claims. This exercise leaves broker-side independent validation, caller-scoped access to the immutable shadow, VSS capture and durable publication open. The desktop does not enable this operation.

## Native acceptance

In a disposable Windows 11 x64 VM, build and stage the example in an administrator-controlled directory following [77-vss-broker-transport-lab.md](77-vss-broker-transport-lab.md). Create two test parent directories on separate local NTFS volumes that the non-elevated caller can write to. From a non-elevated shell run:

```powershell
.\vss_broker_transport_lab.exe --run-path-review C:\VssReview D:\VssReview
```

Use same-account UAC. Check that the elevated dialog shows the unique source, the matching repository on the other drive and two source entries. Run separate Yes, No and Cancel cases and verify the reported outcome and that both parents are empty after each run. During a separate review add an ordinary file to the displayed disposable source, choose Yes and verify the caller refuses the changed census and leaves no generation. Also leave a review open past the deadline and verify a late Yes cannot acquire the lock. Native execution evidence is pending.
