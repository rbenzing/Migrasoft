# Native filesystem inspection and fidelity guards — alpha.6

## Contract
`migrasoft-winfs` isolates the read-only Win32 ABI from the safe core. It owns live `File` handles, uses aligned bounded stream buffers, validates forward offsets, UTF-16 names, sizes and duplicate records, and releases Win32-allocated descriptor strings with `LocalFree`. The probe displays the legacy volume serial/file index, hard-link count and stream names/sizes, and when READ_CONTROL is granted, owner/group/DACL SDDL. It does not read stream contents, SACL, or write permissions. SDDL is diagnostic only, not a lossless security descriptor encoding.

Windows folder backup opens files with final-component reparse-point protection and read sharing only, checks identity and stream inventory on that same handle, and rejects additional streams and multiple links. Directories are queried too. Unknown or unavailable stream enumeration fails closed; no generation is committed (orphan encrypted chunks may remain). No VSS or complete race protection; ancestor resolution still depends on trusted, quiescent directories. This is a content-only backup and does not promise ACL, attributes, timestamps, sparse/compressed layout, stream content or hard-link fidelity. Prior backups are not retroactively validated for source fidelity. Non-NTFS and SMB behavior requires testing.

## Windows lab procedure
Use disposable NTFS fixtures on Windows 11 x64. Run `cargo test --workspace`, then test ordinary files, empty directories, files and directories with named streams, hard links, unreadable ACLs, locked files, junctions, EFS and offline placeholders. Check that ADS and hard-linked files do not create a committed generation and that existing generations and source data remain intact. Verify normal backups and restores still work. Compare inspection output with PowerShell `Get-Item -Stream *`, `Get-Acl` and native link count tools. Test FAT/exFAT, mapped shares and long paths separately; do not claim support from NTFS-only testing. Review ABI declarations, error handling and file-sharing assumptions before enabling privileged operations.

## References
- https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-file_stream_info
- https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-getfileinformationbyhandleex
- https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getfileinformationbyhandle
- https://learn.microsoft.com/en-us/windows/win32/api/aclapi/nf-aclapi-getsecurityinfo
- https://learn.microsoft.com/en-us/windows/win32/api/sddl/nf-sddl-convertsecuritydescriptortostringsecuritydescriptorw
