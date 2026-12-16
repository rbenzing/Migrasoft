# Decision records

Each record is one decision that shaped Migrasoft: what was decided, why, and what it costs. They are short on purpose. How the decision is carried out is in the [design documents](../design/README.md).

| No. | Decision | Status |
|---|---|---|
| [0001](0001-one-full-backup-in-a-wizard.md) | One full backup, made and restored in a wizard | Accepted |
| [0002](0002-replace-the-engine-with-one-stream.md) | Replace the engine: a backup is one stream | Accepted |
| [0003](0003-optional-password-on-by-default.md) | Encrypt with a password that is optional and on by default | Accepted |
| [0004](0004-pair-a-direct-transfer-with-a-code.md) | Pair a direct transfer with a short code | Accepted |
| [0005](0005-carry-application-data-not-applications.md) | Carry an application's data and settings, not the application | Accepted |
| [0006](0006-windows-settings-from-a-fixed-list.md) | Apply Windows settings from a fixed list, all or nothing | Accepted |
| [0007](0007-administrator-rights-only-when-needed.md) | Ask for administrator rights only when they are needed | Accepted |
| [0008](0008-snapshot-from-a-worker-process.md) | Read files in use from a snapshot taken by a worker process | Accepted |
| [0009](0009-a-restore-changes-nothing-unasked.md) | A restore changes nothing the person did not choose | Accepted |
| [0010](0010-engine-without-unsafe-code-or-window.md) | Keep the engine free of unsafe code and of the window | Accepted |
| [0011](0011-read-a-backup-back-after-writing.md) | Read a backup back from the drive after writing it | Accepted |
| [0012](0012-accept-the-curve-library-advisory.md) | Accept the curve library's advisory until `spake2` moves on | Accepted |
| [0013](0013-release-from-a-tag-as-a-pre-release.md) | Release from a tag; stay a pre-release until run on real hardware | Accepted; what the product says of itself is replaced by 0014 |
| [0014](0014-release-candidates-and-a-plain-notice.md) | Number the candidates for 1.0.0, and say plainly who is responsible | Accepted |
| [0015](0015-size-parts-by-the-drive-and-write-in-whole-pieces.md) | Size a backup's parts by the drive, and write and read them in whole pieces | Accepted |
| [0016](0016-the-installer-lets-a-transfer-through-the-firewall.md) | The installer lets a direct transfer through Windows Firewall | Accepted |

## Adding one

Write a record when a decision changes what the product does, what a backup holds, what is trusted, or what the project depends on. A choice that is easy to reverse and affects one file does not need one.

1. Copy the shape below into `NNNN-short-title.md`, with the next number.
2. Say what was decided in the title, as a statement.
3. Add it to the table above.

```markdown
# ADR-NNNN: The decision, as a statement

| | |
|---|---|
| Status | Proposed, Accepted, or Superseded by ADR-NNNN |
| Date | YYYY-MM-DD |
| Decided by | Who |

## Context

What made a decision necessary, and what limits it.

## Decision

What is done.

## Consequences

What follows, including what it costs and what it rules out.
```

## Changing one

An accepted record is history and is not rewritten. To change a decision, write a new record that says what replaces it and why, and set the old one's status to "Superseded by ADR-NNNN". Fixing a link or a spelling is not a change.

A question that is not decided yet is a [proposal](../rfc/README.md), not a record.
