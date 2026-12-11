# 0.10.1 — Native migration follow-up

This is a pre-alpha increment; feature completeness is **not achieved**. It implements two new narrow runtime paths, not full application reconstruction or developer-environment parity. Use a disposable VM and synthetic data only.

## MSI trust review

The desktop can separately review a local MSI against an independently obtained lowercase SHA-256. It validates the local path and opens a read-only file handle denying write/delete sharing, rejects hard links, checks exact hash and size, calls WinVerifyTrust with WINTRUST_ACTION_GENERIC_VERIFY_V2, no UI, whole-chain revocation and cache-only retrieval flags, and closes trust state. The exact return status is displayed. Zero is a point-in-time Windows policy acceptance; nonzero is non-acceptance, which can include missing cached revocation evidence. There is no weaker-policy retry. A valid signature is not proof that the intended vendor signed this particular installer, and cached revocation is not fresh. This review is separate from encrypted bundle staging and is not an authorization to install. No installer process is launched. File/ancestor race protection is incomplete; use trusted quiescent local directories. No new archive format.

## WSL

A separate normal-user workflow reads current-user WSL registration names/versions from the local registry, a preliminary observation rather than a stable API. It uses the system-directory WSL executable, never PATH lookup or a shell. Only fixed export and import arguments are available; names must match a conservative ASCII subset. Export requires exact selected observed name and consent, creates a new trusted local directory, runs `wsl --export` to a TAR, then reports size and hash. The user can add the completed file to the existing encrypted developer export flow. Import requires a trusted staged TAR, independently reviewed matching SHA-256, explicit consent, new name and new local directory. It runs `wsl --import` with WSL 2 selected; success requires observing the new registration. It neither boots the distro nor verifies files within it. No automatic startup, stop, install, update, unregister, cleanup, or force overwrite. The vendor may have background state; quiesce apps manually. Existing 16 GiB per-export limit is checked after export and before import; export can consume more space before rejection. Time limit is four hours on the client process; server-side work may continue after client termination. Inspect failures before retrying. Plaintext TAR exports and review folders may contain secrets; store them in a protected location, then remove manually when appropriate. WSL registry readback may change across versions; no compatibility claim.

## Windows acceptance (not executed)

1. Run workspace tests/clippy and Tauri build on clean Windows 11 Home/Pro x64. Record OS build, SDK, Rust, WebView2 and WSL version.
2. With authorized fixtures, independently hash a known signed MSI and check Windows policy, record the exact trust status. Compare with Windows SDK SignTool `/pa` policy; note differences due to revocation cache. Include unsigned, corrupted, wrong hash, untrusted/expired signing chain and unavailable offline revocation. Verify no network via isolated lab and no UI or child installer process. Confirm handle/state cleanup and source unchanged. No signing or trust-store changes by Migrasoft.
3. In a disposable VM, create a test WSL distro, put a synthetic sentinel file inside, quiesce it, export to a new folder, check SHA-256, capture through developer exports, verify and stage into a different directory. Import as new name with expected hash; confirm original distro untouched. Manually boot new distro and compare sentinel content, permissions and app behavior. Test WSL1 export/WSL2 import, missing WSL, wrong hash, name collision, existing directory, UAC-elevated process refusal, untrusted paths, low storage and interruption. Inspect and manually clean lab resources; never unregister real distro.
4. Test UI in actual Tauri, visual baselines, accessibility and mutation targets. Record failures; keep GA gates open until acceptance evidence is reviewed.

References (Microsoft documentation):
- https://learn.microsoft.com/en-us/windows/win32/api/wintrust/nf-wintrust-winverifytrust
- https://learn.microsoft.com/en-us/windows/win32/api/wintrust/ns-wintrust-wintrust_data
- https://learn.microsoft.com/en-us/windows/win32/api/wintrust/ns-wintrust-wintrust_file_info
- https://learn.microsoft.com/en-us/windows/win32/seccrypto/example-c-program--verifying-the-signature-of-a-pe-file
- https://learn.microsoft.com/en-us/windows/wsl/basic-commands
- https://learn.microsoft.com/en-us/windows/win32/api/sysinfoapi/nf-sysinfoapi-getsystemdirectoryw
