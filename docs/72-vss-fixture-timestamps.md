# VSS synthetic file timestamp round trip

The elevated lab requester reads each fixed fixture file's creation and last-write FILETIME from the same verified shadow handle that supplies the bytes. The new `MVF2` frame carries both timestamp pairs as four big-endian 64-bit integers before the original two synthetic byte strings. It retains the existing pipe size limit. Build both lab executables together because the child requires the new frame version.

The child checks the frame size, version, exact synthetic contents and the normal repository FILETIME range. It writes the two pairs into the existing authenticated manifest fields. After archive import and restore it independently compares both restored timestamp pairs to the original frame. The lab checks file creation and modification times. Directory timestamps and other metadata remain outside this handoff.

Run the disposable repository acceptance from `docs/65-vss-native-acceptance.md`. Confirm the child reports matching bytes and file timestamps after restore, then run controlled refusal and verify cleanup. Use a filesystem that supports the existing timestamp restoration path. Windows execution and production snapshot capture remain pending.

API reference [GetFileTime](https://learn.microsoft.com/windows/win32/api/fileapi/nf-fileapi-getfiletime).
