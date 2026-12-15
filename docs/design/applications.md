# Applications

Code: [applications.rs](../../crates/migrasoft-core/src/applications.rs), [application_settings.rs](../../crates/migrasoft-core/src/application_settings.rs). Decision: [ADR-0005](../adr/0005-carry-application-data-not-applications.md).

## Purpose

Decide which folders and registry keys are an application's own, carry them, and say which applications to install again. Windows records this link nowhere, so it is worked out from names.

## Listing what is installed

The list is what Windows shows under "Installed apps": the uninstall entries for the PC and for the signed-in user, without updates and system components, one entry per name.

## Finding data folders

Each folder one and two levels below `AppData\Roaming`, `AppData\Local` and `AppData\LocalLow` is a candidate.

| Candidate | Belongs to an application when |
|---|---|
| One level: `Roaming\Zoom` | It is the application's name as a whole ("7-Zip" for "7-Zip 24.08 (x64)", but not "Zoom" for "ZoomIt"), or one of the words that name the product |
| One level, named after a word the application shares with its publisher | Only when the application has no other name, or the folder holds files of its own |
| Two levels: `Local\Google\Chrome` | The first is a word of the publisher or the publisher in full (`SimonTatham`), and the second is the application's name or a word of it |

Two things never count:

- Words such as "x64" and "32" are not part of a name.
- The large publishers' shared folders (`Microsoft`, `Google`, `Mozilla`, `Adobe` and others) are never one application's own at the first level; their sub-folders are matched product by product.

Microsoft 365 has an explicit list of its folders, because they are named after its parts (templates, signatures, dictionaries and each program's settings).

Folders that no installed application claims are returned separately, so that the wizard can offer the data of portable programs and command-line tools.

Inside the chosen folders, cache and crash-report folders are left out (`Cache`, `Code Cache`, `GPUCache` and the like). They are often most of a browser's size and are rebuilt.

## Finding registry keys

The same name rules are applied to the keys one and two levels below `HKEY_CURRENT_USER\Software`. A key is carried whole, with every key below it.

- These keys are never candidates: `Microsoft`, `Classes`, `Policies`, `Clients`, `Wow6432Node`, `RegisteredApplications`, `ODBC`, `Python`.
- A publisher's key is not one application's because it holds a value of its own. For a folder, holding files is a sign; for a key, a stray value is not.
- What is listed for an application is what a backup of it will hold: a key over 1 MiB, or one that does not fit in the 5 MiB all applications share, is not offered.
- The list of keys is read until two readings agree, because Windows lists keys by position and a key added or removed at that moment would otherwise be seen twice or missed.

## Carrying

- **Data** travels inside its profile, so it lands in the right place on restore.
- **Registry keys** are the `application-settings` document. One value that cannot be read, or is of a kind that is not carried, is left out and the rest of the key is kept. A key that cannot be read when the backup is made is left out and named in the result.
- **The list** is the `applications` document. On the new PC it is compared with what is installed there. An application in another version counts as installed.

## Putting registry settings back

They belong to the signed-in user of the old PC, so they are written only when that user's profile is restored into the signed-in user's profile here.

- Everything in the document is checked before the first key is made. A document that names a key outside the applications' own, or under Windows' keys, writes nothing at all.
- A value this PC already has is kept or replaced by the same choice as application data.
- A text value that names the old profile's folder, as a whole path or the start of one, is written naming the new one. `C:\Users\Ann\notes.txt` becomes `C:\Users\ann.smith\notes.txt`; `C:\Users\Annabel` is left alone.
- The result says how many values were written, kept and could not be written.

## Limits

- An application whose folder is named after neither it nor its publisher is not matched (Brave, in `BraveSoftware\Brave-Browser`). It is listed to install again unless its folder is picked from the unclaimed list.
- Settings below Windows' own keys are not carried, which leaves out Microsoft Office's options. See [RFC-0001](../rfc/0001-office-store-apps-and-pins.md).
- Microsoft Store applications keep their data under `Local\Packages`, which is not carried.
- Saved passwords and cookies in Chromium browsers are encrypted to the Windows account on the old PC and do not open on the new one. Bookmarks, history and settings carry over.
- Applications installed only for another user are not listed, because only the signed-in user's registry is read.
- A registry value that names a folder other than the profile is left as it is.
- A key holding a value whose name is 2,000 characters or longer is not carried: the registry library does not read such names safely.

## How it is tested

The name rules were run against the 48 applications on the development PC, which changed them twice: Microsoft 365 was first given all of `AppData\Local\Microsoft`, and an ODBC driver was given Windows' list of database connections. A key of the test's own is found, carried, removed and put back through the real registry. The development PC's own keys (33 keys and 285 values of four applications) are written into a scratch key and read from there again, and are the same in every byte. Forged documents write nothing.

The rules have been checked on one PC. Every other PC is a chance to find a folder they get wrong.
