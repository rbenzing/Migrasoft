# Standard local account provisioning (0.10.22)

This is an administrator-operated companion workflow, not an elevated desktop broker. Run only on a trusted, disposable Windows 11 destination during acceptance testing. Obtain the source SID from the authenticated personal-backup preview. The script does not authenticate its manually supplied source SID; the existing personal merge independently binds the actual authenticated source SID and destination token.

From elevated 64-bit Windows PowerShell 5.1:

```powershell
.\scripts\windows-provision-profile.ps1 -Name MigratedUser -SourceSid S-1-5-21-1-2-3-1001
.\scripts\windows-provision-profile.ps1 -Name MigratedUser -SourceSid S-1-5-21-1-2-3-1001 -Apply
```

Replace the example SID. Preview does not mutate accounts. Apply requires typing the exact name and entering a new password through a SecureString prompt. The script creates a disabled account, ensures membership of the localized built-in Users group by SID, checks direct local group memberships, then enables and reads back the account. Failure after creation attempts to disable it; no account deletion or password reset. Account creation is not transactional; inspect failures manually. Run on a quiescent destination with trusted administrator and local group policy. Direct group enumeration is not an effective privilege proof and does not cover user-right assignments or group-policy changes.

Sign in interactively as the new local user to let Windows initialize the profile. Run Migrasoft non-elevated, verify the current destination SID matches the receipt and approve the authenticated personal merge. Do not manually edit ProfileList or copy NTUSER.DAT. Microsoft account provisioning/association remains manual via Windows Settings, and no source credentials or DPAPI secrets are migrated. No unattended initialization or other-user merge yet.

## Native acceptance procedure (NOT RUN)

1. On a disposable Windows 11 Home and Pro VM, preview an unused name and verify no account exists. Try a pre-existing account and group name, invalid SID and cancelled approval; verify no mutation.
2. Apply using a password complying with local policy; verify returned SID and direct group memberships, absence from Administrators, and enabled state. Repeat with same name and verify rejection without password changes.
3. Sign in interactively. Confirm a standard, non-elevated token and matching ProfileList directory identity through Migrasoft. Restore a test personal capture; verify source and destination SIDs and output data.
4. Test password-policy rejection and membership-enumeration failure; inspect any newly created account and ensure it is disabled or record failure. Test localized Windows and machine policy restrictions.
5. Independently inspect effective privileges and any unexpected direct or indirect group membership. Remove test account only through explicit lab cleanup after sign-out.

The script has not been parsed or executed in Windows PowerShell in this environment. Static/reference tests are not native proof. The script is outside the portable EXE; integrated provisioning, UAC authorization, rollback and Microsoft account migration remain GA blockers.
