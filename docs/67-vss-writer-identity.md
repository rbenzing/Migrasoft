# VSS writer identity census

The isolated requester records the class and instance IDs returned by each writer metadata document and requires the instance to match the ID reported by enumeration. The initial census rejects null IDs and repeated instances. Different instances of the same writer class are allowed.

At both writer status checkpoints the requester requires every instance exactly once, with the same class ID, an allowed writer state and an explicit `S_OK` writer result. A mismatch exits through the existing abort and snapshot cleanup path. This only verifies the lab writer census. Production backup of writer components remains open.

## Native acceptance

Build and run the disposable repository lab from `docs/65-vss-native-acceptance.md` and the controlled cleanup case from `docs/66-vss-failure-cleanup.md`. In a test build, change a reported class while keeping the same instance and confirm refusal followed by cleanup. Verify that two distinct instances of a class pass when both match. Windows SDK compilation and execution remain pending.

API reference [IVssExamineWriterMetadata::GetIdentity](https://learn.microsoft.com/windows/win32/api/vsbackup/nf-vsbackup-ivssexaminewritermetadata-getidentity).
