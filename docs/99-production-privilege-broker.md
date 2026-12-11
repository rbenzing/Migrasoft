# Production privilege broker and IPC

Migrasoft 0.10.69 makes the same-executable UAC broker available in the standard Windows desktop build. Its first production operation reads the change-journal status for one fixed local NTFS volume. It returns the journal ID, retained USN range and configured capacity. [Windows journal query](https://learn.microsoft.com/windows/win32/api/winioctl/ni-winioctl-fsctl_query_usn_journal)

In **App inventory**, enter the NTFS drive letter and preview the drive, serial and volume GUID. Approve the read, accept UAC under the same account and confirm the exact volume in the elevated dialog. The worker independently re-resolves the volume before querying it. Declining returns without a query. An unreadable or unavailable journal returns a scoped error.

The protocol uses a randomly named first-instance local pipe, fixed operation and reply frames, a fresh challenge, and exact scope binding. Both processes verify the expected peer PID, primary token, account, session and executable file identity. The elevated process starts through an internal worker mode before WebView. Consent expires on timeout or caller exit. The worker exits after the acknowledgment or a protocol failure. Alternate-account UAC is refused.

This operation reads journal metadata. It does not read journal records or back up data. Production VSS, account creation, filesystem and registry writes remain separate operations requiring their own authorization and handling. The native acceptance run should cover successful same-account UAC, cancellation, stale volume identity, malformed frames, timeouts and alternate-account refusal.
