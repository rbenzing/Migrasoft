# ADR-0006: Apply Windows settings from a fixed list, all or nothing

| | |
|---|---|
| Status | Accepted |
| Date | 2026-12-14 |
| Decided by | Engineering; the owner chose which families to add |

## Context

Windows keeps its settings in thousands of registry values, most undocumented, many refused to other programs, some overridden by policy. Writing the wrong one can leave a desktop in a state the person cannot explain.

## Decision

Settings are a fixed list in the code. Each rule names one value, how it is stored and the range it may hold. Nothing outside the list is read or written.

- A rule is on the **write list** only when Windows accepts the write and acts on it. The rest are read and listed for the person to set by hand.
- Applying is **all or nothing**: every value is checked before the first write, and a failure part-way puts back what was changed.
- A backup's settings are checked against the rules when written and when read. A value outside its range is refused.
- They are the **signed-in user's own preferences**, the same values the Settings app writes. A company policy still decides what Windows does.

## Consequences

- Adding a setting means adding a rule and checking it against a real PC. Two rules shipped in 0.11.0 named values Windows no longer uses; a test now holds the File Explorer rules against Windows' own list.
- Other accounts' settings are not carried: their registry is not loaded.
- Start and taskbar pins, default apps, Wi-Fi passwords and printers are left out, because Windows does not let another program set them reliably.
- One refused write stops every setting from being applied, and the result says so.
- An earlier check that refused to write "when a policy controls these settings" was removed: it stopped every real PC. See [Windows settings](../design/windows-settings.md).
