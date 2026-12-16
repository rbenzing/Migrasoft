# Data model

What a Migrasoft backup holds, on a drive and on the wire. There is no database: the backup is the only stored data, and the app keeps nothing between runs.

The relations between these things are drawn in [erd.md](erd.md). How they are written and read is in the [design documents](design/README.md).

## Layers

A backup is one stream, read in order. The same stream is written to a drive or sent to another PC.

| Layer | Unit | Defined in |
|---|---|---|
| Storage | Part files in a folder, or one connection | [stream.rs](../crates/migrasoft-core/src/backup/stream.rs) |
| Blocks | Up to 1 MiB each, compressed and sealed | [stream.rs](../crates/migrasoft-core/src/backup/stream.rs) |
| Records | Begin, directories, files, documents, End | [record.rs](../crates/migrasoft-core/src/backup/record.rs) |
| Documents | Named JSON or bytes: the application list, settings, registry settings, desktop picture | One module each, below |

## On a drive

```text
D:\
  Migrasoft Backup OFFICE-PC 2026-12-14\      the backup
    backup-0001.msb                            part 1: the whole backup, or at most 2 GiB on FAT
    backup-0002.msb                            part 2
    ...
```

- The folder is named `Migrasoft Backup <PC name> <date>`, with the date by the PC's own clock. Characters in the PC's name that a folder name cannot hold become `-`. A second backup on the same day gets ` (2)`, up to ` (99)`.
- While it is being written the folder is named `<name>.partial`. It takes its real name only when the backup is whole, so a folder with a backup's name always holds a whole backup. The restore screen does not offer `.partial` folders.
- A part ends only between blocks. A backup is split into parts of 2 GiB on a FAT drive, which cannot hold a file of 4 GiB, and on a drive that does not say what it is; on NTFS, exFAT and ReFS it is one part. A reader takes parts of any size, so the size is not recorded. See [ADR-0015](adr/0015-size-parts-by-the-drive-and-write-in-whole-pieces.md).

## Part header

Every part starts with the same 92 bytes, except for the part number.

| Bytes | Field | Value |
|---|---|---|
| 0–3 | Magic | `MSBK` |
| 4–5 | Version | `1`, big-endian |
| 6 | Protection | `0` none, `1` password, `2` key agreed for a transfer |
| 7 | Reserved | `0` |
| 8–23 | Backup id | 16 random bytes |
| 24–39 | Salt | 16 random bytes, for the password |
| 40–71 | Key | 32 random bytes when there is no password; otherwise zero |
| 72–87 | Key check | 16 bytes derived from the key and bytes 0–71 |
| 88–91 | Part number | Big-endian, from 0 |

The key that seals the blocks is never the password or the stored key itself. It is derived with HKDF-SHA256 from a master key, the backup id and the first 72 bytes of the header, so a header from one backup does not open another.

| Protection | Master key | Who can read the backup |
|---|---|---|
| Password | Argon2id of the password and salt: 64 MiB, 3 passes, 1 lane | Whoever knows the password |
| Key | Agreed by the two PCs for one transfer; stored nowhere | The PC that knew the code |
| None | Stored in the header | Anyone who has the backup. It is still checked for damage |

A wrong password is told apart from damage by the key check.

## Blocks

```text
length   4 bytes, big-endian. The top bit marks the last block of the backup.
sealed   that many bytes: AES-256-GCM over (codec byte + data), with a 16-byte tag
```

- Data is at most 1 MiB before compression. The codec byte is `0` for stored as it is, `1` for Zstandard (level 3), whichever is smaller.
- The nonce is 12 bytes: three zero bytes, the block number as 8 bytes big-endian, and one byte that is `1` for the last block. This is the STREAM construction. Blocks cannot be reordered, dropped, repeated or cut off at the end without the reader noticing.

## Records

Inside the blocks is a sequence of records. Each is a kind byte, a 4-byte big-endian length, and that many bytes.

| Kind | Name | Payload |
|---|---|---|
| 1 | Begin | JSON: the backup's description. Exactly one, first |
| 2 | Directory | JSON: an entry |
| 3 | File | JSON: an entry. Followed by its data |
| 4 | Data | Up to 256 KiB of the file's bytes |
| 5 | File end | 8-byte size, then the 32-byte BLAKE3 digest of the data stored |
| 6 | File abort | Empty. The file stopped being readable; what was stored of it is discarded on restore |
| 7 | Document | The length of its name as 2 bytes big-endian, the name, then its bytes |
| 8 | End | JSON: the totals. Exactly one, last |

A file's size is not known until it has been read, so it is written at the end. The documents come before the folders, so that a restore can show what the backup holds before reading the files.

### Begin

```json
{
  "created": 1797297600,
  "computer": "OFFICE-PC",
  "roots": [
    { "id": "profile-1", "kind": "profile", "label": "Ann", "origin": "C:\\Users\\Ann" },
    { "id": "folder-2", "kind": "folder", "label": "Projects", "origin": "D:\\Projects" }
  ],
  "documents": ["applications", "settings"],
  "expected": { "files": 48210, "bytes": 66035220480 }
}
```

| Field | Meaning |
|---|---|
| `created` | Seconds since 1970-01-01 UTC |
| `computer` | The PC the backup was made on |
| `roots` | The top-level folders: `kind` is `profile` or `folder`; `origin` is where it was on the old PC |
| `documents` | The names of the documents this backup will hold |
| `expected` | What the backup was counted to hold before it started. Used for progress, and for the warning when a drive may be too small |

### Entry

```json
{
  "root": 0,
  "path": ["Documents", "Taxes", "2026.xlsx"],
  "kind": "file",
  "modified": 1797206400000000000,
  "created": 1790000000000000000,
  "read_only": false,
  "hidden": false,
  "system": false
}
```

`root` is an index into `roots`. `path` is one name per element, never a string with separators. Times are nanoseconds since 1970-01-01 UTC and may be absent.

### End

```json
{
  "files": 48190,
  "directories": 3120,
  "bytes": 66001112233,
  "skipped": 20,
  "skipped_listed": [
    { "root": 0, "path": "Documents\\Shortcut to share", "reason": "a link or junction (not followed)" }
  ]
}
```

Every skipped item is counted. The first 2,000 are listed, in at most 512 KiB of text.

## Documents

| Name | Content | Schema | Module |
|---|---|---|---|
| `applications` | The applications chosen, with the data folders and registry keys found for each | `1` | [applications.rs](../crates/migrasoft-core/src/applications.rs) |
| `settings` | The signed-in user's Windows settings | `5` | [settings.rs](../crates/migrasoft-core/src/settings.rs) |
| `application-settings` | The applications' registry keys, with every value | `1` | [application_settings.rs](../crates/migrasoft-core/src/application_settings.rs) |
| `desktop-picture` | The picture file itself: JPEG, PNG or BMP, at most 12 MiB | none | [desktop_picture.rs](../crates/migrasoft-core/src/desktop_picture.rs) |

A document is at most 16 MiB and a backup holds at most 64.

### `applications`

```json
{
  "schema": 1,
  "applications": [
    {
      "name": "PuTTY",
      "version": "0.81",
      "publisher": "Simon Tatham",
      "data": [["AppData", "Roaming", "PuTTY"]],
      "registry": [["SimonTatham", "PuTTY"]]
    }
  ]
}
```

`data` holds folders below a profile. `registry` holds keys below `HKEY_CURRENT_USER\Software`; it may be absent. The data itself is not here: it travels inside its profile.

### `settings`

```json
{
  "schema": 5,
  "values": { "theme.apps_light": 0, "region.short_date": "M/d/yyyy" },
  "omitted": { "touch.feedback": "unavailable", "start.layout": "missing" }
}
```

Every setting in the app's list appears exactly once, in `values` or in `omitted`. A value is a number or text, according to the setting. `omitted` says why there is no value: `missing`, `unavailable` or `invalid`.

### `application-settings`

```json
{
  "schema": 1,
  "profile": "C:\\Users\\Ann",
  "applications": [["SimonTatham", "PuTTY"]],
  "keys": [
    {
      "path": ["SimonTatham", "PuTTY", "Sessions", "work"],
      "values": [{ "name": "HostName", "kind": 1, "data": "6500780061006d0070006c0065000000" }]
    }
  ]
}
```

`profile` is the old profile's folder, so that values naming it can be made to name the new one. `kind` is Windows' number for the type of value; `data` is its bytes in hexadecimal, as Windows stores them. Every key lies in or below one of `applications`.

## Direct transfer

A transfer is one TCP connection to port 47474 on the new PC.

| Direction | Bytes |
|---|---|
| old → new | `MSXF`, version `2`, a 33-byte SPAKE2 message |
| new → old | A 33-byte SPAKE2 message |
| old → new | A 32-byte proof that it holds the key |
| new → old | `1` and its own 32-byte proof, or `0` for a wrong code |
| old → new | The backup: one part header with protection `2`, then blocks |
| new → old | A 32-byte receipt made from the key, once the whole backup has been read |

To be found, the new PC answers a UDP broadcast on the same port: the question is `MSXF?`, the answer is `MSXF!`, the port as 2 bytes big-endian, and the PC's name.

## Limits

| What | Limit | Why |
|---|---|---|
| Files in a backup | None | The stream is not indexed |
| Size of one file | None | Stored as it is read |
| Top-level folders | 256 | |
| Documents | 64, of 16 MiB each | A document is held in memory |
| Depth of a path | 512 names | NTFS paths end at 32,767 characters |
| JSON record | 1 MiB | |
| Skipped items listed | 2,000, in 512 KiB | The End record must always fit |
| Password | 1 to 4,096 bytes; the interface asks for at least 8 characters | |
| Registry settings | 1 MiB for one application, 5 MiB in all, 1,024 applications, 32 levels | They are a document |
| Desktop picture | 12 MiB | It is a document |

## What a reader refuses

A backup may be damaged, or made by someone else to do harm. Before anything is written from it:

- a block that does not match its seal, a block out of order, a missing or foreign part, and a stream that ends early are errors;
- a field the reader does not know is an error (`deny_unknown_fields`), so a record is never half-understood;
- every name in a path must be a valid Windows file name, so no entry can leave its root or name a device;
- a file whose data does not match its size and digest is not given its name;
- a document that is not what its module writes is refused whole: a setting outside its range, a registry key under `Microsoft`, `Classes` or `Policies`, a picture that is not a picture.

## Compatibility

Released versions must stay readable. Version 0.11.0 is the first of this format.

| Thing | Version now | Rule |
|---|---|---|
| Stream | `1` | A newer version is refused with "made by a newer version". There is no older one |
| Begin, Entry, End | Not numbered | New fields would be refused by released readers, so none can be added without a new stream version |
| `settings` | `5` | Schema `4` (written by 0.11.0) is read and upgraded: region choices become numbers, and two settings it read from the wrong place are dropped. Any other schema is refused, and the restore screen says the settings are there and why they are not applied |
| `applications` | `1` | Another schema is treated as no list |
| `application-settings` | `1` | Another schema is refused |
| Transfer | `2` | Both PCs must run a version that speaks it |

Backups made by 0.10.x and earlier used another engine and cannot be opened.
