# Windows Backup settings coverage

Open **Windows preferences** and select **Inspect settings on this PC**. Search and filter the catalog by Windows settings location or migration option. In **Restore / verify**, select a Windows preferences generation, enter the repository secret and choose **Review settings coverage with selected backup** to include archived observations.

The catalog gives 281 Windows 11 and project-specific settings stable IDs, Windows locations and migration options. Automatic restore eligibility uses the destination build, the signed-in profile, applicable input hardware, existing values, access to write the specific registry value, and the app's conservative policy guard. Other entries point to the relevant Windows screen, application inventory, provider-supported workflow or administrator review. Apply only the changes offered by the separate preference comparison and approval flow.

## Capture and recovery

The app defines 41 capturable preferences and 29 eligible for automatic restoration where supported. The 14 added preferences use Win32 system parameters for wheel scrolling, touch-contact feedback, and selected Sticky Keys, Filter Keys and Toggle Keys options. Typed accessibility changes preserve the other flags and timing fields supplied by Windows. Each approved plan binds the current profile, repository, source generation and destination values. Before applying a change, the desktop saves and verifies an encrypted checkpoint. The recovery view finds that checkpoint after restart and rechecks present values before any recovery write.

The settings snapshot format is version 3. Earlier version 1 and 2 snapshots remain readable. Entries added after an older snapshot was made are reported as unavailable in that snapshot. Credential items refer to their network administrator or provider workflow. Changes to Windows Update or sync policies stay with Windows or the responsible administrator.

## Evidence and native fixtures

The machine-readable crosswalk is `crates/migrasoft-core/catalog/windows-backup-11.txt`. Each entry's test ID is `WIN-<group>.<item>`, using its group and item fields. The group's location identifies both the source fixture control and its destination counterpart. A mapped entry references a single fixed Rust rule. The Win32 entries use the documented SystemParametersInfo action for that preference. Legacy registry observations are retained as guarded compatibility candidates.

For each automatic entry, use two Windows 11 Home or Pro profiles with known distinct settings and record both exact builds. Set the source and destination values using Windows, capture and preview, apply with consent, and check the effective destination behavior. Reopen the repository and recover the original destination value from the encrypted checkpoint. Repeat with the value missing or read-only, the relevant device absent, a blocked policy, and an intervening change. Use the entry ID, exact builds, observation, rollback outcome and any sign-out requirement in the result. For a manual entry, verify the named control and instructions and record any hardware, app or build dependency. For a protected or external entry, verify no automatic registry write or credential collection is offered.

The project uses Microsoft's [Windows Backup Settings Catalog](https://support.microsoft.com/en-us/windows/experience/backup-recovery/windows-backup-settings-catalog), [SystemParametersInfo](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-systemparametersinfow) and [contact visualization definitions](https://learn.microsoft.com/en-us/windows/win32/winmsg/contact-visualization).
