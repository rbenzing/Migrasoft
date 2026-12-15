# Entity relationships

How the things in a backup relate to each other. Migrasoft has no database, so these are not tables: they are the records and documents of one backup, described field by field in the [data model](data-model.md).

```mermaid
erDiagram
    BACKUP ||--|{ PART : "is stored as"
    BACKUP ||--|| BEGIN : "starts with"
    BACKUP ||--|| TOTALS : "ends with"
    BEGIN ||--o{ ROOT : "lists"
    BEGIN ||--o{ DOCUMENT : "announces"
    ROOT ||--o{ ENTRY : "holds"
    TOTALS ||--o{ SKIPPED : "lists"
    ROOT ||--o{ SKIPPED : "is where"
    DOCUMENT ||--o| APPLICATION_LIST : "may be"
    DOCUMENT ||--o| SETTINGS : "may be"
    DOCUMENT ||--o| REGISTRY_SETTINGS : "may be"
    DOCUMENT ||--o| DESKTOP_PICTURE : "may be"
    APPLICATION_LIST ||--o{ APPLICATION : "lists"
    APPLICATION ||--o{ DATA_FOLDER : "has"
    APPLICATION ||--o{ REGISTRY_KEY_PATH : "has"
    DATA_FOLDER }o--|| ROOT : "travels inside a profile"
    SETTINGS ||--|{ SETTING : "has one per rule"
    REGISTRY_SETTINGS ||--|{ APPLICATION_KEY : "carries"
    APPLICATION_KEY ||--|{ KEY : "is made of"
    KEY ||--o{ VALUE : "holds"
    REGISTRY_KEY_PATH ||--o| APPLICATION_KEY : "is carried as"
    SETTINGS ||--o| DESKTOP_PICTURE : "says how it is fitted"

    BACKUP {
        bytes id "16 random bytes"
        int version "1"
        string protection "none, password or key"
    }
    PART {
        int number "from 0"
        string file "backup-0001.msb"
    }
    BEGIN {
        int created "seconds, UTC"
        string computer
        int expected_files
        int expected_bytes
    }
    ROOT {
        string id "profile-1, folder-2"
        string kind "profile or folder"
        string label
        string origin "path on the old PC"
    }
    ENTRY {
        int root "index of its root"
        list path "one name per element"
        string kind "directory or file"
        int modified "nanoseconds, UTC"
        int created "nanoseconds, UTC"
        bool read_only
        bool hidden
        bool system
        int size "files only, at the end"
        bytes digest "files only, BLAKE3"
    }
    TOTALS {
        int files
        int directories
        int bytes
        int skipped
    }
    SKIPPED {
        int root
        string path
        string reason
    }
    DOCUMENT {
        string name "unique in the backup"
        bytes content "at most 16 MiB"
    }
    APPLICATION {
        string name
        string version
        string publisher
    }
    DATA_FOLDER {
        list path "below a profile, starts with AppData"
    }
    REGISTRY_KEY_PATH {
        list path "below HKCU Software"
    }
    SETTINGS {
        int schema "5"
    }
    SETTING {
        string id "such as region.short_date"
        string value "a number or text, or the reason it has none"
    }
    REGISTRY_SETTINGS {
        int schema "1"
        string profile "the old profile folder"
    }
    APPLICATION_KEY {
        list path "an application's own key"
    }
    KEY {
        list path "that key or one below it"
    }
    VALUE {
        string name
        int kind "Windows' type number"
        string data "hexadecimal"
    }
    DESKTOP_PICTURE {
        bytes picture "JPEG, PNG or BMP"
    }
```

## Reading the diagram

| Relation | Rule the code enforces |
|---|---|
| Backup to parts | One or more parts, all with the same backup id, numbered without a gap |
| Begin to roots | At most 256, with ids that differ even when case is ignored |
| Begin to documents | At most 64. A document must be announced in Begin, and can be written once |
| Root to entries | An entry names its root by index and can only lie below it: every name in its path is a valid file name |
| Root kind `profile` | Restored only into a profile folder on the new PC. Two roots are never given the same destination |
| Application to data folders | The folders are paths, not data. The data is ordinary entries inside the profile root it came from, and is restored with that profile |
| Application to registry key paths | The list says which keys were found; the `application-settings` document holds their values. A key path with no carried key was too large or unreadable when the backup was made |
| Registry settings to profile | They belong to one user. They are put back only when that user's profile is restored into the signed-in user's profile |
| Application key to keys | Every key lies in or below an application's own key, and none lies under Windows' own keys |
| Settings to setting | Exactly one per rule in the app's list, with a value or the reason there is none |
| Settings to desktop picture | The two fit settings are applied only when the picture is in the backup |

## What is not in a backup

- **Programs.** Only the list of what was installed, to install again.
- **Other users' registry.** Windows settings and registry settings are the signed-in user's.
- **`NTUSER.DAT`** and the files beside it, which are a profile's registry and cannot be given to another account.
- **Links, junctions and online-only cloud files.** Each is counted and listed as skipped.
- **Caches** inside application data, which applications rebuild.
