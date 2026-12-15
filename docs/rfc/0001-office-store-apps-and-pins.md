# RFC-0001: Carry Microsoft Office options, Store applications, and Start and taskbar pins?

| | |
|---|---|
| Status | Open |
| Opened | 2026-12-14 |
| Decision for | The owner |

## The question

"Application state" today means an application's data folders under `AppData` and its keys below the user's `Software` key ([ADR-0005](../adr/0005-carry-application-data-not-applications.md)). Three things a person may expect to come with them are left behind. Should any of them be carried?

1. **Microsoft Office's options:** ribbon and toolbar changes, recent files, autocorrect entries, trusted locations.
2. **Microsoft Store applications' data.**
3. **Start and taskbar pins.**

## What is known

| | Where it lives | Why it is left out today |
|---|---|---|
| Office options | `HKCU\Software\Microsoft\Office`, plus files in `AppData` that are already carried (templates, signatures, dictionaries) | Everything under `Software\Microsoft` is Windows' own territory and is never read or written. The key also holds licensing and sign-in state that must not be copied |
| Store applications | `AppData\Local\Packages\<package>`, with settings in a format owned by Windows | The data is tied to the package's identity and version, and Windows manages the folder. Putting files into it behind Windows' back is not supported |
| Pins | A binary value and a database owned by the Start menu | Windows does not let another program set them reliably. This is recorded as a product decision in [PRODUCT.md](../../PRODUCT.md) |

Not known: how much of Office's key is safe to carry, key by key. That would need to be worked out on a PC with Office set up, and checked on a second one.

## Options

**A. Leave all three out.** Keep saying so in the README and on the result screen. No work, no risk.

**B. Carry a named list of Office's sub-keys.** For example the options and recent-file lists of each program, never licensing or identity. It is the first exception to "never under `Microsoft`", so it needs its own allow-list, its own tests on real Office installs, and upkeep as Office changes. A wrong key can leave Office asking to be repaired.

**C. Carry Store applications' folders.** Unsupported by Windows and likely to break applications. Not recommended under any option.

**D. Carry pins.** Not possible reliably. Not recommended under any option.

## Recommendation

**A, leave all three out.** Office brings some of its settings with the account it signs in to, and its templates, signatures and dictionaries are files that are already carried. B is the only option with real value, and it costs an exception to the rule that keeps this app out of Windows' own keys. If people moving PCs report missing Office settings, reopen this with B and a list of the keys they missed.
