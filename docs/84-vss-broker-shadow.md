# Verified requester token on the VSS shadow

The disposable broker example has a separate `--run-shadow-access` mode. Its approval dialog explicitly names the volume-level snapshot operation. On Yes, the worker duplicates the pinned requester’s primary token, strips privileges other than ordinary traversal, and reopens the guarded live fixture under the duplicate. It obtains the source volume GUID from the verified open directory and rechecks the requester’s token before starting VSS.

The worker calls the fixed native companion synchronously with the verified token and the handle-derived volume GUID and serial. The companion verifies the token type, impersonation level, elevation, user and session. It creates a new synthetic tree on the selected fixed NTFS volume. The same restricted token is used for directory listing and file reads on the synthetic shadow. No arbitrary source path is passed to the companion. VSS setup, writer checks, abort and deletion run outside impersonation. Any access denial, writer failure, cleanup failure, or lost identity continuity prevents an affirmative result.

The shadow mode uses operation 6. The metadata-only path review remains operation 5. The broker checks the response, acknowledges the exact transcript, and then follows the existing caller-side fixture revalidation and temporary writer coordination. The existing 120-second approval and handshake limit also applies to this experiment. A timeout cannot yield approval. A VSS call already in progress can still be unwinding, so the native inventory should be checked after the worker exits.

The companion DLL belongs beside the opt-in example in a trusted administrator-controlled directory. The example uses its exact sibling path and the Windows system directory for dependency search. Do not ship or use the lab binaries with real data. Native execution, general approved-source traversal, and durable repository publication are still open. The integrated mode reads only the new synthetic tree and publishes no backup generation.

## Native acceptance

In a non-elevated Windows 11 x64 MSVC developer shell, build with:

```powershell
powershell -NoProfile -File labs\vss\build-broker-shadow-lab.ps1
```

Record both executable hashes. Copy the example and companion DLL together to an administrator-controlled location on a disposable VM. Use two existing writable test parent directories under separate local NTFS volumes. From a non-elevated interactive shell run:

```powershell
.\vss_broker_transport_lab.exe --run-shadow-access E:\VssReview F:\VssReview
```

Record shadow IDs and `Migrasoft-VSS-Lab-*` root entries before and after each run on the isolated VM. Select Yes and verify the caller reports a synthetic shadow read and cleanup, both inventories match, and the temporary parent directories are empty. Repeat with No and Cancel. Check that no shadow operation runs on refusal. Also repeat the changed-identity case from [83-vss-requester-token.md](83-vss-requester-token.md), and check the standalone allow/deny cases in [82-vss-limited-shadow-access.md](82-vss-limited-shadow-access.md). The opt-in integration has no native runtime evidence yet.
