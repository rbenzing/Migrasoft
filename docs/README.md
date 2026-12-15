# Migrasoft documentation

[PRODUCT.md](../PRODUCT.md) says what the product is and is not. [CHANGELOG.md](../CHANGELOG.md) says what each release changed. The documents here say how the product is built, why it is built that way, and how ready it is.

| Document | What it answers |
|---|---|
| [Architecture (C4)](architecture/c4.md) | What the parts are, where each runs and how they talk to each other |
| [Data model](data-model.md) | What a backup is on a drive and on the wire, field by field, and what may change without breaking old backups |
| [Entity relationships](erd.md) | How the things in a backup relate: roots, entries, documents, settings, keys |
| [Design documents](design/README.md) | How each part works, what it refuses, and what it does when something fails |
| [Decision records (ADR)](adr/README.md) | The decisions that shaped the product, each with its reason and its cost |
| [Proposals (RFC)](rfc/README.md) | Questions that are still open, with the options and a recommendation |
| [Production readiness review (PRR)](prr.md) | What has been verified and where, what has not, and what must be true before this stops being a pre-release |

## Where to start

- **To change the code:** read the [architecture](architecture/c4.md), then the [design document](design/README.md) for the part you are changing.
- **To change the backup format:** read the [data model](data-model.md) first. Released backups must stay readable.
- **To understand why something is the way it is:** look in the [decision records](adr/README.md).
- **To decide whether to rely on it:** read the [production readiness review](prr.md).

## Keeping these true

A document that disagrees with the code is worse than none. Change them in the same commit as the code.

| When you | Update |
|---|---|
| Add, remove or move a module, process or connection | [architecture/c4.md](architecture/c4.md) |
| Change anything a backup or a transfer holds | [data-model.md](data-model.md) and, if the relations change, [erd.md](erd.md) |
| Change how a part behaves or what it refuses | Its [design document](design/README.md) |
| Make a decision that changes direction | A new [decision record](adr/README.md). An accepted record is not rewritten; a new one supersedes it |
| Find a question that needs the owner | A new [proposal](rfc/README.md). When it is decided it becomes a decision record |
| Verify something on real hardware, or find it does not work | [prr.md](prr.md) |
| Release | [CHANGELOG.md](../CHANGELOG.md) |
