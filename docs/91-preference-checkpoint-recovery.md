# Windows preference checkpoint recovery

Migrasoft 0.10.61 saves an encrypted checkpoint before applying approved current-user numeric registry preferences. The checkpoint captures only the approved settings, the source generation, the previous and requested values, and the destination profile's SID, volume and directory identity. Migrasoft rereads the checkpoint before writing and holds a repository reader lease while it applies the changes. A repository-keyed authentication tag distinguishes checkpoints created by the restore operation from ordinary backup files with the same name. Ordinary preference backups retain their existing format.

## Recover after interruption

In **Restore / verify**, unlock the same repository and choose **Find preference checkpoints**, or enter the exact checkpoint ID. Reactivate a retired checkpoint through Backup retention if you need to recover it. On the original Windows profile, choose **Preview preference recovery** and review the original, requested and current values. Re-enter the repository secret and approve the eligible values.

A live value equal to its original value needs no write. A value equal to the requested value is eligible to restore after explicit approval. Conflicting and unavailable values stay in place. Equal values can have another source, so the preview cannot determine who changed an individual value. Registry and policy checks run again before writing, and each successful write is read back. If recovery stops midway, a fresh preview reflects what remains. The checkpoint stays encrypted in the repository and follows its retention policy.

The operation covers the existing 15-setting allowlist on a verified local non-elevated current profile. Registry writes and rollback are conditional and use the existing policy guard. Concurrent external registry writers can still change values between reads and writes. Registry readback verifies stored values. Effective Windows settings and native interruption behavior need separate Windows 11 verification.
