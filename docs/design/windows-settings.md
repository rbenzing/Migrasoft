# Windows settings

Code: [settings.rs](../../crates/migrasoft-core/src/settings.rs), [preference_restore.rs](../../crates/migrasoft-core/src/preference_restore.rs), [desktop_picture.rs](../../crates/migrasoft-core/src/desktop_picture.rs), [user_preferences.rs](../../crates/migrasoft-winfs/src/user_preferences.rs). Decision: [ADR-0006](../adr/0006-windows-settings-from-a-fixed-list.md).

## Purpose

Read the signed-in user's Windows preferences on the old PC, apply the ones that can be applied on the new PC, and list the rest with their old values for the person to set by hand.

## The list

There are 76 rules. Each names a setting, where Windows keeps it, how it is stored and the values it may hold. 63 are applied on the new PC; 13 are read and listed only.

| Family | Examples | Applied |
|---|---|---|
| Theme | Light or dark for apps and for Windows, transparency | Yes |
| Mouse and keyboard | Pointer speed, swapped buttons, repeat delay and speed, wheel lines | Yes |
| File Explorer | File extensions, hidden files, item check boxes, folder size in tips, compressed files in color | Most |
| Taskbar | Alignment, Task View button, search box | Yes |
| Taskbar | Widgets button | No: Windows refuses the write |
| Desktop picture | How it is fitted and tiled | With the picture |
| Region | 29 formats: dates, times, numbers, currency, first day of the week, measurement | Yes |
| Accessibility keys | Sticky Keys, Filter Keys, Toggle Keys | Yes |
| Start, typing, touch keyboard, Game Mode | Start layout, autocorrect, key label size | No: listed only |

### How a setting is stored

| Encoding | In the registry | Example |
|---|---|---|
| Number | `REG_DWORD` | `AppsUseLightTheme` |
| Number as text | `REG_SZ` holding digits | `MouseSensitivity`, `iFirstDayOfWeek` |
| Text | `REG_SZ` | `sShortDate` |
| System | Not in the registry: read and set through `SystemParametersInfo` | Sticky Keys |

A value is read strictly. A number must be stored exactly as the app would write it ("10", not "010"), so that what is read can be put back as it was. The code that lists a PC's settings and the code that writes them read a value the same way, so a setting that is listed is one that can be written.

### A setting with no value

A new PC has no value for some settings until someone changes them. Four rules say what Windows does without one. Such a setting is read as that, and created when the old PC's differs: taskbar alignment (centred), the Task View button (shown), folder size in tips (on), compressed files in color (off).

The File Explorer rules are held against Windows' own list of the Folder Options settings (`HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Advanced\Folder`) by a test, on whatever PC runs it: the value each is kept in, and what Windows does without one.

## Applying

1. Read this PC's settings.
2. Sort each setting in the backup: the same here, to be changed, or to set by hand (not on the write list, or this PC has no such setting).
3. Check that every setting to be changed still holds the value just read.
4. Write each one and read it back.
5. Check them all once more.
6. If any step fails, put back what was written, in reverse.

| Result | Meaning |
|---|---|
| Applied | Every setting that differed now has its value from the backup |
| No changes | Nothing was written: nothing differed, or a check before writing failed |
| Rolled back | A write failed and the settings already written were put back |
| Recovery required | A write failed and not every setting could be put back. The settings to check are listed with both values |

After applying, running programs are told that the region formats and the taskbar changed, the way the Settings app tells them. Nothing is applied on a Windows older than build 22621 (Windows 11 22H2).

## The desktop picture

The picture that is showing is carried as a file: the file the person chose, or Windows' own copy of it when that file is over 12 MiB, of another kind than JPEG, PNG or BMP, or gone. A slide show or Windows spotlight becomes that one picture. A plain desktop carries nothing.

On the new PC the picture is saved in `%LOCALAPPDATA%\Migrasoft`, under a temporary name first, and set through Windows. Windows is then asked what the picture is, and anything but that file is reported as not set. A picture of another kind from an earlier restore is removed once the new one shows.

The two fit settings are applied only when the picture is in the backup, and before it, so that the picture is shown with the right fit.

## What it refuses

- A backup's settings saved with another list of settings. The restore screen says they are there and why they are not applied. Settings from 0.11.0 are read and upgraded.
- A value outside its rule's range, text longer than Windows allows a format, and text with control characters or characters that reverse its direction.
- A picture that does not begin like a JPEG, PNG or BMP.

## Limits

- The settings are the signed-in user's. Other accounts' settings are not carried.
- Some settings take effect only after signing out.
- The regional format itself (the locale) is not carried, only its formats.
- Start and taskbar pins, default apps, language, Wi-Fi passwords and printers are not carried.
- A picture file that begins like a picture and is not one is still set, and shows as a plain desktop.
- A setting that had no value before a failed apply comes back holding the value Windows acted on without one.
- Whether Windows spotlight on a new PC later replaces a carried picture is not known. See [RFC-0003](../rfc/0003-desktop-picture-and-windows-spotlight.md).

## How it is tested

Applying and rolling back on a stand-in store; the real registry code on a scratch key; reading the development PC's real settings and checking that the listing and the writing code agree. On the CI runner only, because they change a desktop: the short date format and the taskbar alignment are changed for real and put back, and a JPEG, a PNG and a bitmap are each set as the desktop picture and read back.

No setting has yet been changed on a desktop someone uses: see the [readiness review](../prr.md).
