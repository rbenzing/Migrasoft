# VSS lifecycle hardening (0.10.23)

Scope: FS-017, BAK-001, RES-016, P03. Still an isolated disposable-VM lab, not a production backup feature.

The requester records the unique non-null instance IDs returned from writer metadata, requires exactly those instances in status reports after snapshot creation and after synthetic capture, and rejects failed/unexpected states. This is deliberately strict; legitimate writer churn fails the lab rather than being silently ignored. The fixed sibling child is created suspended and assigned to a kill-on-close job with a single-process limit before it can execute. The requester checks deletion of a registered snapshot even if DoSnapshotSet failed. It still aborts rather than signals successful backup of writer components, since it only captures synthetic files. RPC/provider calls can block beyond the requested async timeout. The trusted elevated lab directory is a prerequisite, not a production trust boundary.

Native acceptance: build using labs/vss/build-repository-lab.ps1 in a disposable Windows VM. Run the existing repository-lab command; verify writer counts and successful second status check, no residual shadow copies, and restored synthetic contents. Test missing writer status and child timeout/job assignment failure in a controlled fault-injection lab; verify no unrelated snapshots/processes affected. These cases have not been run natively. The independent Python policy tests only exercise the intended census contract.

Remaining: authenticated operation-specific broker, least-privilege path authorization, handle-relative source traversal, multi-volume capture, selected writer components and durable completion semantics, crash recovery and native testing. Do not use lab for arbitrary user data.

References: Microsoft Learn [Determining Writer Status](https://learn.microsoft.com/en-us/windows/win32/vss/determining-writer-status), [Aborting VSS Operations](https://learn.microsoft.com/en-us/windows/win32/vss/aborting-vss-operations).
