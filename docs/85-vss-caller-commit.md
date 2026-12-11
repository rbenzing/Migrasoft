# Caller-owned commit of synthetic VSS data

The opt-in broker example has a separate `--run-shadow-backup` mode. It uses the same pinned requester token and verified volume as [84-vss-broker-shadow.md](84-vss-broker-shadow.md). Its consent dialog explicitly authorizes one disposable repository generation. Metadata-only path review and shadow-access-only checks keep their previous behavior.

The native companion retains the timestamps and bytes that it reads from verified synthetic shadow handles. Its capture export returns the fixed 96-byte MVF2 frame only after the writer checks, snapshot deletion confirmation and fixture cleanup succeed. Operation 7 returns the frame to the requesting process after the affirmative decision byte. The client accepts it only with its exact original scope and path transcript and a successful worker acknowledgement. The payload itself contains only a format marker, file bytes and timestamps. The repository secret stays with the caller.

The caller validates the fixed format, expected file bytes and four FILETIME fields before taking the writer lock. It rechecks the source census, caller identity and authenticated repository, keeps the destination guards and its existing lease through the commit, then verifies the encrypted generation after releasing the lease. The lab verifies that exactly one two-file generation was published and removes the disposable repository. No or Cancel leaves the initialized disposable repository without a generation or writer-lock marker.

The lab exercises the existing encrypted repository publication and verification path. Production still needs traversal of arbitrary approved source entries, full Windows publication durability and crash recovery, and native acceptance of the complete path. The limited token still reads only a newly created synthetic fixture. The existing 120-second lab deadline applies.

## Native acceptance

Build and stage both binaries as described in [84-vss-broker-shadow.md](84-vss-broker-shadow.md) on a disposable Windows 11 x64 VM. From the non-elevated same-account test shell run:

```powershell
.\vss_broker_transport_lab.exe --run-shadow-backup E:\VssReview F:\VssReview
```

Run with Yes, No, and Cancel. Check the positive commit-and-verification message only on Yes. Repeat with the replacement case from [83-vss-requester-token.md](83-vss-requester-token.md), and confirm a late Yes after the deadline fails. Compare shadow IDs and synthetic root entries before and after each run. The two writable test parent directories should be empty after the command exits. Keep the disposable VM until any timed-out worker has exited and its cleanup has been inspected.
