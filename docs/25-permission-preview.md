# 0.5.1 — Standalone permission snapshots and identity preview

Scope: FS-005, FS-006, USR-007, USR-008 (partial), SEC-024. No ACL application.

The user explicitly selects one ordinary local entry. The native boundary opens it with READ_CONTROL and checks its identity and security descriptor twice. Only owner, primary group and DACL are requested. The Windows-returned descriptor is accepted only in self-relative form, revision 1, bounded to 64 KiB. The lexical/ancestor checks are not race-proof; use quiescent trusted test directories only. Exact-byte recheck can conservatively refuse an entry if Windows changes descriptor layout. No elevation or SACL request.

The parser bounds offsets, lengths, SID subauthorities and ACE count, rejects overlapping fields, null/absent DACLs, unsupported control bits, object/callback and non-basic ACEs. It preserves ordered allow/deny entries, full 32-bit access masks, flags and the protected-DACL bit. A valid empty DACL is reported distinctly, not treated as unrestricted. Unused ACL capacity is not interpreted. Inherited entries require explicit review; this is not an effective access calculation.

The standalone encrypted `migrasoft-permissions-v1.json` generation includes source path, entry kind and hex descriptor. It can be exported/imported and verified via normal repository operations; older readers can recover the JSON as ordinary data. It does not capture the file contents or change ordinary folder backup semantics. Protect decrypted JSON and displayed SIDs as sensitive metadata. No plaintext temporary file is written by capture.

The mapping preview accepts only explicitly supplied, unique canonical NT account SID pairs (RID >=1000), from observed principals. No account lookup, group equivalence, identity authentication or rights grants are performed. A small set of fixed well-known SIDs is shown unchanged for review, not automatically authorized. Other identities remain unresolved. The UI has no Apply button. No descriptor from an archive is passed to a Windows security API.

Acceptance before ACL writes: real Windows native build and fixture tests; account ownership verification; safe handle-relative target binding and reparse protection; inheritance and group-equivalence analysis; explicit owner/DACL change plan; checkpoint, rollback and lockout prevention; adversarial testing of privileged broker; effective-access and post-write verification. Tree-wide capture, SACL, advanced ACEs, VSS and actual live profile restoration are not implemented here.

References: Microsoft Win32 GetSecurityInfo, GetSecurityDescriptorControl, GetSecurityDescriptorLength, Absolute and Self-Relative Security Descriptors, ACCESS_ALLOWED_ACE, ACL and ACE_HEADER documentation. See https://learn.microsoft.com/en-us/windows/win32/api/aclapi/nf-aclapi-getsecurityinfo and https://learn.microsoft.com/en-us/windows/win32/secauthz/absolute-and-self-relative-security-descriptors .
