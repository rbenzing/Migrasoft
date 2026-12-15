# ADR-0010: Keep the engine free of unsafe code and of the window

| | |
|---|---|
| Status | Accepted |
| Date | 2026-12-14 |
| Decided by | Engineering |

## Context

The product needs a desktop window, direct calls into Windows, and code that parses backups made by strangers. Mixing the three makes each harder to test and to trust.

## Decision

Three layers, each depending only on the ones below it:

- **Engine** (`migrasoft-core`): the backup format, what goes into a backup, restore and transfer. It forbids unsafe code and knows nothing of the window. Its portable parts build and are tested on Linux as well.
- **Windows layer** (`migrasoft-winfs`): every direct call into Windows, and the one C++ file.
- **Application** (`apps/desktop`): a Tauri 2 shell with a React interface. The interface can only call the app's own commands. It has no file, shell or network permissions, and the folder picker is opened by a command, not by the page.

## Consequences

- The engine is tested without a window: over 150 tests run in seconds.
- A fault in the interface cannot read or write a file by itself. Every path it sends is checked by the command layer.
- The interface's tests replace the commands with sample data, so they cannot find faults in the real backend. The real app has to be driven as well: see the [readiness review](../prr.md).
- The installer is small (under 3 MB) because it uses the WebView2 Runtime that Windows 11 already has.
- See the [architecture](../architecture/c4.md).
