# Windows repository pipe smoke

The existing Windows CI job compiles both lab executables, then calls `vss-lab.exe --repository-pipe-smoke`. This mode dispatches before drive, COM or VSS initialization. It supplies the fixed synthetic file bytes and distinct sub-second FILETIMEs to the same bounded pipe, handle allowlist, suspended launch and child job used by the VSS requester. The child uses the existing temporary encrypted repository, archive export/import, restore and explicit byte and timestamp readback.

The CI step requires the requester to exit successfully and both the requester and repository child to report completion. It retains the smoke log for review. The smoke command uses the runner's existing per-user temporary directory, and it can also be run from a normal non-elevated Windows shell with both binaries in the same directory and NTFS temporary storage.

This exercises the Windows handoff and temporary repository when the workflow runs. The disposable-VM acceptance still covers actual snapshot creation, writer state and cleanup. No hosted or disposable Windows run was performed for this increment.
