# Native VSS lab consent review

The test-only non-elevated approval path displays the canonical source and existing repository paths and the count of observed source entries. The paths are quoted and escaped to prevent control or direction-changing characters from altering the review. The lab refuses paths that cannot fit within its display bound.

The native dialog offers Yes, No and Cancel, with No selected by default. Only the Windows Yes result can proceed. The pending approval still has its original two-minute lifetime. On affirmation the existing lab rechecks the caller, source and repository before acquiring the writer lock, and repeats the checks with the lock held. The prompt authorizes this lab check only. It will create neither a shadow copy nor a backup generation.

In a standard-user interactive Windows session, configure the two disposable NTFS fixture parents from `docs/62-vss-repository-binding.md`. Run `cargo test -p migrasoft-core native_vss_dialog_review -- --ignored --nocapture`. Choose No or Cancel in the first prompt and Yes in the second. Confirm the first leaves no writer marker, the second excludes a repository reader until release, and the repository remains empty. Repeat with a separate test run to inspect any UI failures. Native execution and privileged broker consent remain open.

API reference [MessageBoxW](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-messageboxw).
