# ADR-0015: Size a backup's parts by the drive, and write and read them in whole pieces

| | |
|---|---|
| Status | Accepted |
| Date | 2026-12-16 |
| Decided by | The owner, after testing on real PCs |

## Context

The owner backed up 39 GB to a USB drive in about an hour, and saw 2 GB part files on a drive formatted NTFS, which can hold a file of any size.

Measured on a 115 GB USB stick (NTFS) on the development PC:

| What | Speed |
|---|---|
| The stick, written in one file, once its fast cache is used up | 20 MB/s |
| The same, in pieces of 1 MiB and 21 bytes, as a backup's blocks fall | 4 MB/s |
| The same, in pieces of 8 MiB, each starting at a multiple of 8 MiB | 19 MB/s |
| A 3.2 GB backup, writing each block as it was sealed | 6.5 MB/s |
| The engine alone, with nothing written | 200 MB/s |

The engine was not the limit; the shape of the writes was. The read-back check then ran at 730 MB/s, faster than the stick can read: Windows answered from memory what it had just written, which [ADR-0011](0011-read-a-backup-back-after-writing.md) noted as a limit.

## Decision

- A backup is split into parts of 2 GiB only on a drive whose file system cannot hold a larger file, or does not say what it is. On NTFS, exFAT and ReFS it is one file. Every released reader takes parts of any size, so the format does not change.
- Parts are written in pieces of 8 MiB, each starting at a multiple of 8 MiB from the start of the file, but for the last.
- Parts are read in pieces of 8 MiB, past Windows' cache, so that the check after a backup reads what the drive gives back.

## Consequences

- The same 3.2 GB backup to the same stick took 128 s instead of 421 s, at the stick's own speed. The check took 23 s instead of 4 s, because it now reads the stick.
- The check is what ADR-0011 meant it to be on every drive, not only on backups too large to stay in memory.
- A backup on NTFS or exFAT cannot be copied as it is onto a FAT32 drive. Restoring from it needs no such copy.
- Each open part holds 8 MiB of memory while it is written or read.
- A file system that refuses to be read past the cache is read through it, as before.
