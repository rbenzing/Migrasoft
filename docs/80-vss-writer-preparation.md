# VSS writer preparation and cleanup

The disposable VSS requester now gathers writer status immediately after `PrepareForBackup` and before `DoSnapshotSet`. Each result must match the instance and class identity from the metadata census. In the preparation checkpoint, every writer must report success and be stable. After snapshot creation and after the synthetic capture, the requester also accepts writers waiting for backup completion. The capture checkpoint follows the final shadow path and identity verification.

The requester attempts `AbortBackup` on every exit after a successful `StartSnapshotSet`, including cases where adding a volume, preparing the writers or gathering preparation status fails. Cleanup attempts deletion even if abort fails. The requester checks snapshot absence when VSS returned a snapshot ID. This synthetic copy-mode lab deliberately terminates with abort because it only backs up its own fixture.

The source-bound evidence checker expects preparation, snapshot creation, repository round trip, capture verification and cleanup in that order. The controlled failure expects preparation, snapshot creation, refusal and cleanup. Both require a consistent, nonzero writer count across the checkpoints that ran.

Run both disposable Windows 11 procedures in [65-vss-native-acceptance.md](65-vss-native-acceptance.md) and [66-vss-failure-cleanup.md](66-vss-failure-cleanup.md), then check the sealed results with the updated evidence checker. Native execution, a controlled writer preparation failure on Windows and production capture remain pending. The production path still needs authorization for a real source and destination, caller-scoped shadow reads, durable publication and writer completion tied to the actual outcome.

Microsoft documents the [writer status checkpoints](https://learn.microsoft.com/en-us/windows/win32/vss/determining-writer-status) and the [abort obligation after starting a snapshot set](https://learn.microsoft.com/en-us/windows/win32/api/vsbackup/nf-vsbackup-ivssbackupcomponents-abortbackup).
