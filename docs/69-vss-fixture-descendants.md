# VSS synthetic fixture descendant provenance

The requester records the live NTFS IDs of the fixture root, nested directory and both files before taking the snapshot. It opens each corresponding shadow entry without following a final reparse point and checks its type, resolved NT device path and file ID. The two content checks read from the same handles used for identity validation.

The requester keeps the four shadow handles open across the optional synthetic repository round trip. After the repeat writer census, it confirms the snapshot device and rechecks the four handles before aborting and deleting the snapshot. A different NTFS file with identical bytes fails the identity check.

Run the normal disposable VSS repository acceptance and controlled refusal from `docs/65-vss-native-acceptance.md` and `docs/66-vss-failure-cleanup.md`. In a test build, vary a descendant's expected file ID or resolved path and confirm refusal and cleanup. Native Windows SDK verification and production shadow access enforcement remain open. This is limited to the fixed synthetic tree.
