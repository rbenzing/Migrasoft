# Bounded VSS synthetic fixture pipe

The requester stages a small binary frame in an anonymous pipe and closes the writer before launching the fixed lab child. The only command option is `--snapshot-fixture-pipe`. The handle allowlist contains the read end of that pipe and duplicated standard output and error handles. The child still starts suspended and joins the existing one-process job before resuming.

The original 0.10.40 frame starts with ASCII `MVF1` and carries the two verified synthetic byte strings in fixed order. The requester caps the frame at 128 bytes. The Rust child reads at most one byte beyond the expected frame size to detect extra data and checks the exact header, length and contents before touching a repository. Source paths, shadow handles and payload bytes are absent from the command line.

Rebuild both binaries and run the disposable repository acceptance from `docs/65-vss-native-acceptance.md`. Check missing, short, oversized and altered frames in the disposable lab. Confirm the child's standard output and error are captured in the requester logs. This is a fixed synthetic-only contract. Native execution and operation-specific production data transport remain open.

API reference [Creating processes](https://learn.microsoft.com/windows/win32/procthread/creating-processes).

The current frame includes timestamps as described in `docs/72-vss-fixture-timestamps.md`.
