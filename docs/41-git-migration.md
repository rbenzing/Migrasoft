# 41 — Git migration adapter (0.10.10)

Status: source implemented for a restricted subset; native Rust and Windows execution not verified. APP-013/014/017/020, SEC-024, RES-016 remain partial.

## Workflow

1. Select an independently trusted local Git installation (full executable path), an ordinary trusted and quiescent Git repository, and a new protected output directory outside that repository. Approve plaintext export.
2. The adapter checks normal-user execution on Windows, ordinary paths and source layout, refuses shallow/linked/alternate-object repositories, and captures the current SHA-1 ref map (including HEAD). Git creates a bundle using `--all`; `bundle verify` and `bundle list-heads` are checked against pre/post source refs. The SHA-256 and size are checked again after verification.
3. Use the existing encrypted developer export workflow, selecting the `GitBundle` artifact and approving its content hash. No archive format change or new Rust dependency.
4. On recovery, stage the encrypted artifact and review the original SHA-256. Approve recovery to a new protected directory. The adapter verifies the hash before creating the destination, uses local bundle-only mirror cloning without checkout, templates or submodule recursion, compares all advertised refs including HEAD, runs `git fsck --full --strict --no-reflogs`, removes the origin configuration, and verifies input integrity again. The recovered bare mirror is for subsequent user review, not a live working tree.

## Boundaries and risks

No Git executable is bundled or downloaded. The chosen Git installation, helpers, configuration, source/bundle and parents must be trusted; this is not a sandbox or signature check. Git-specific inherited environment overrides are removed, prompts and nonlocal transport are disabled, and the hooks path points at a new empty directory. Local configuration and native Git dependencies still execute in the user's security context. Do not use untrusted repositories or hostile concurrent filesystem locations. On Windows the input bundle and selected executable have held read-sharing handles, but handle/path race resistance is incomplete. Git subprocesses are bounded by a per-command timeout (descendants are not guaranteed terminated); stdout capture is capped at 2 MiB and ref count at 10,000. Bundle size is limited to 16 GiB on validation, not during vendor creation. No disk quota or bounded pack expansion guarantee. Failure leaves plaintext staging data; do not treat partial output as verified. No overwrite or automatic rollback. SHA-1 repositories with UTF-8 refs and HEAD only; replace refs rejected. Uncommitted files, reflogs, symbolic ref identity (HEAD object compared, branch selection may differ), configs, credentials, LFS payloads, submodule repos, hooks and worktrees are not migrated. Strict fsck may reject older repositories. No native execution evidence yet.

## Acceptance

On a disposable Windows VM, install a reviewed Git for Windows version. Run the explicit native fixture from the repository root:

```powershell
$env:MIGRASOFT_TEST_GIT = 'C:\Program Files\Git\cmd\git.exe'
cargo test -p migrasoft-core native_bundle_roundtrip -- --ignored
```

Also test a trusted sample repository containing branches, tags, dirty files, LFS pointers and submodules; verify the documented exclusions, encrypted export/staging, exact refs and objects in the bare mirror, no origin or checkout, wrong-hash/no-overwrite handling, and no unexpected network connections. Test path and process failures, insufficient space, cancellation, and Windows sharing semantics. Record observed tool versions and outcomes in QA evidence. Independent Python tests exercise Git CLI assumptions only; CI native fixture is authored, not run here.
