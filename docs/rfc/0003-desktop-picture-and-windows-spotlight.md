# RFC-0003: What should happen to a carried desktop picture when the new PC shows Windows spotlight?

| | |
|---|---|
| Status | Open: needs a test on a real PC before it can be decided |
| Opened | 2026-12-14 |
| Decision for | Engineering for the test; the owner if the fix changes what the app writes |

## The question

Migrasoft sets the old PC's desktop picture on the new PC ([Windows settings](../design/windows-settings.md#the-desktop-picture)). A new Windows 11 PC often shows Windows spotlight on its desktop, which changes the picture by itself. If spotlight stays switched on after Migrasoft sets the picture, the person's picture may be replaced a day later, and the restore will have said it was set.

## What is known

- The picture is set with `SystemParametersInfo(SPI_SETDESKWALLPAPER)` and then read back. On the CI runner this works for a bitmap, a JPEG and a PNG, and Windows reports the file it was given.
- The CI runner's desktop does not show spotlight, so that test says nothing about this question.
- On the development PC, which shows an ordinary picture, `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Wallpapers\BackgroundType` is `0` and `HKCU\Software\Microsoft\Windows\CurrentVersion\DesktopSpotlight\Settings\EnabledState` is `0`.
- Community sources give `BackgroundType` as 0 picture, 1 plain color, 2 slide show, 3 spotlight, and `EnabledState` as 1 when spotlight is on. Microsoft documents neither value.

Not known, and not found in any source that could be read:

- whether setting the picture this way switches the desktop from spotlight to "Picture";
- whether spotlight replaces the picture later if it does not;
- whether the same holds for a slide show.

One report says that writing those two registry values by hand did not switch spotlight off on a recent build. It is a single report.

## Options

**A. Test first.** On a real PC with spotlight on the desktop: restore a backup with a picture, read both values, sign out and in, and look again the next day. Ten minutes of work and a day of waiting. Every other option depends on the answer.

**B. If the picture stays: do nothing.** Record the result in the [readiness review](../prr.md) and close this.

**C. If spotlight takes the desktop back: say so.** The result screen would say that the picture was set and that spotlight is on and may replace it, with where to turn it off. No undocumented writes.

**D. If spotlight takes the desktop back: turn it off.** Either through the documented desktop-wallpaper interface, if that switches the mode, or by writing the two values above. Writing undocumented values is exactly what [ADR-0006](../adr/0006-windows-settings-from-a-fixed-list.md) avoids, and the one report says it does not work on its own.

## Recommendation

**A now.** Then B if the picture stays, and C if it does not. D only if the documented interface is shown to switch the mode on a real PC: a picture the person has to set again is a smaller fault than a setting changed behind their back.
