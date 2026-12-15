# AGENTS.md

Instructions for coding agents working in this repository, and for the subagents they start. People should read [README.md](README.md) first.

## What this is

Migrasoft makes one full backup of a Windows 11 PC (user profiles, application data, Windows settings) and puts it on a new PC, from a drive or straight over a network. It is a Rust engine with a Tauri 2 window and a React interface.

[PRODUCT.md](PRODUCT.md) defines the product and wins over everything else. Its first rule is to keep it simple: one path, in order. Do not add a feature, an option or a concept that is not on that path. If a request seems to need one, stop and ask.

## Read before you work

The documentation is in [docs/](docs/README.md). Read the rows that match your task before you change or judge anything. They are short, and they say what the code is supposed to do, which the code alone does not.

| If your task is to | Read first |
|---|---|
| Find your way around, or explain how parts fit | [docs/architecture/c4.md](docs/architecture/c4.md) |
| Change what a backup or a transfer holds | [docs/data-model.md](docs/data-model.md), [docs/erd.md](docs/erd.md) |
| Change backup, restore, verify or the job | [docs/design/backup-and-restore.md](docs/design/backup-and-restore.md) |
| Change direct transfer, pairing or discovery | [docs/design/direct-transfer.md](docs/design/direct-transfer.md) |
| Change how application data or registry keys are found or carried | [docs/design/applications.md](docs/design/applications.md) |
| Add or change a Windows setting, or the desktop picture | [docs/design/windows-settings.md](docs/design/windows-settings.md) |
| Touch snapshots, the worker process or administrator rights | [docs/design/snapshots-and-elevation.md](docs/design/snapshots-and-elevation.md) |
| Change a screen, a command or the job's status | [docs/design/wizard.md](docs/design/wizard.md), [PRODUCT.md](PRODUCT.md) |
| Question or reverse an earlier choice | [docs/adr/](docs/adr/README.md) |
| Work on something not yet decided | [docs/rfc/](docs/rfc/README.md) |
| Review, test, or say whether something is ready | [docs/prr.md](docs/prr.md) |
| Release | [README.md](README.md#-releases), [docs/adr/0013](docs/adr/0013-release-from-a-tag-as-a-pre-release.md), [docs/adr/0014](docs/adr/0014-release-candidates-and-a-plain-notice.md) |

If a document and the code disagree, say so in your report. Do not pick one silently.

## Where things are

| Path | What |
|---|---|
| `crates/migrasoft-core` | The engine. No unsafe code, no window. Backup format, selection, restore, settings, transfer |
| `crates/migrasoft-winfs` | Every direct call into Windows, and the one C++ file |
| `apps/desktop/src-tauri` | The command layer and the job thread. A separate Cargo workspace |
| `apps/desktop/src` | The React interface |
| `apps/desktop/tests` | Browser tests of the interface, with the commands replaced by sample data |
| `apps/desktop/real-app` | The script that uses the built program through its own window, and what the CI jobs around it need |
| `docs` | Architecture, data model, design, decisions, proposals, readiness |

## Commands

Windows 11 with the MSVC Rust toolchain and Node.js 26. Run all of these before you say a change is done; CI runs the same ones.

```powershell
# from the repository root
cargo fmt --all -- --check
cargo fmt --manifest-path apps/desktop/src-tauri/Cargo.toml -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo clippy --locked --manifest-path apps/desktop/src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --locked --workspace
cargo test --locked --manifest-path apps/desktop/src-tauri/Cargo.toml
cargo deny check

# from apps/desktop
npm ci
npm run build        # type check and bundle
npm run test:ui      # browser tests; needs `npx playwright install chromium` once
```

A documentation-only change needs none of these, but check that its links resolve and its Mermaid diagrams render.

When CI fails, the failing tests and their messages are repeated as annotations on the check run, so the job log is not needed to read them.

## Rules of this project

**The backup format is a promise.** Released backups must stay readable. `Begin`, `Entry` and the totals refuse unknown fields, so a new field breaks every released reader: read [docs/data-model.md](docs/data-model.md#compatibility) before touching them. A document's schema number changes when its content does, with a tested upgrade from the released one.

**A backup is not trusted.** Check every name, count and length from a backup or a connection before acting on it, and add a test with a forged input.

**Unsafe code and Windows calls go in `migrasoft-winfs`.** The engine forbids unsafe code. The interface has no plugin permissions and must not be given any: add a command instead.

**A Windows setting is a claim about Windows.** Before adding or changing a rule, check the value's name, type and default on a real PC, read only, and against Windows' own definitions where they exist. Two rules shipped naming values Windows no longer uses.

**Tests must not change the PC they run on.**
- Registry tests write only below a scratch key of their own under `HKEY_CURRENT_USER\Software`, and remove it. A test whose key cannot be removed fails. Never create test keys directly under `HKEY_CURRENT_USER`: Windows protects some paths there and will not delete them.
- A test that changes a real setting or the desktop picture runs only when the `CI` environment variable is set.
- Do not change the real desktop, settings or profile of the PC you are working on to try something out.

**Passing tests are not proof that the app works.** The browser tests replace the backend with sample data. After changing a command, the engine or the wizard's flow, build the program and use it through its window with `apps/desktop/real-app/app.mjs`: make test files, back them up to a drive, restore them elsewhere without applying settings, and compare. The commands are at the top of that file and in the README's Testing section. CI does the same with the installed program on fresh machines, where it also applies settings; the script refuses to install or to apply settings anywhere else.

**Say what happened.** Never weaken a test, silence a warning or hide an error to make a check pass. Report what you ran and what it showed, what you did not run, and what you are unsure of. If something was verified only on the CI runner, or not at all, say that; [docs/prr.md](docs/prr.md) is where it is recorded.

**Words in the interface are plain.** Profiles, applications, settings, drive, password. Never "repository", "generation" or "chunk". Do not invent evidence, testimonials or numbers.

**Keep the documents true, in the same change.**

| You changed | Update |
|---|---|
| A module, process or connection | `docs/architecture/c4.md` |
| What a backup or transfer holds | `docs/data-model.md`, and `docs/erd.md` if relations changed |
| How a part behaves, what it refuses, its limits | Its file in `docs/design/` |
| A decision | A new record in `docs/adr/`; accepted records are not rewritten |
| What has been verified, or found not to work | `docs/prr.md` |
| Anything a user will notice | `CHANGELOG.md` |

**Versions agree.** The version is written in `Cargo.toml`, `apps/desktop/src-tauri/Cargo.toml`, `apps/desktop/src-tauri/tauri.conf.json`, `apps/desktop/package.json` and `package-lock.json`, and `CHANGELOG.md` needs a `## <version> ` section. CI fails while they differ.

**Commit, push, tag and release only when asked.** Work on a branch, not on `main`. A tag named `v<version>` publishes a release.

## Starting a subagent

A subagent knows only what its brief tells it, plus this file where its tool loads it. It has not seen the conversation. Do not assume it knows the product, the rules above or which documents matter.

Put these in every brief:

1. **The goal,** in one or two sentences, and what is out of scope.
2. **The documents to read first,** by path, from the table above. Name them; do not say "see the docs".
3. **The files or folders** the work is in.
4. **The rules that apply,** copied from this file if they matter for the task. Always include the two about not changing the PC and about reporting what was and was not run.
5. **What to send back:** findings with `file:line`, what was run and its result, and what is uncertain.

Which documents a subagent needs depends on what it is asked to do:

| The subagent is asked to | Give it |
|---|---|
| Explore or map code | `docs/architecture/c4.md`, then the design document for the area |
| Implement a change | The design document for the area; `docs/data-model.md` if a format is involved; the decision records it names |
| Review code | The design document's "What it refuses" and "Limits"; `docs/data-model.md#what-a-reader-refuses`; the relevant decision records. Give it the code, not your conclusion |
| Verify or test | `docs/prr.md` and the Commands section above |
| Research an open question | The proposal in `docs/rfc/`, including what is already known |
| Write or update documents | `docs/README.md` for which document owns what, and the "Writing one" section of that folder's README |

A subagent that changes behaviour updates the documents too, or says in its report which ones are now out of date.

## Done means

- The change does what was asked and nothing else.
- Tests cover the new behaviour, including a failure path.
- Every command above passes, or you have said which did not run and why.
- The documents that describe what you changed are updated.
- Your report says what was verified, where, and what was not.
