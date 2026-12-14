//! Win32 ABI isolated here. Each FFI call uses a live owned File handle or allocated
//! buffer. No security descriptor writes, privilege changes, or remote requests.
use super::{MAX_BUFFER, Stream, parse_streams};
use std::{
    ffi::c_void,
    fs::{File, OpenOptions},
    io,
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::Path,
    ptr,
};
const READ_ATTRIBUTES: u32 = 0x80;
const SHARE_READ: u32 = 0x1;
const SHARE_WRITE: u32 = 0x2;
const LIST_DIRECTORY: u32 = 0x1;
const ADD_FILE: u32 = 0x2;
const ADD_SUBDIRECTORY: u32 = 0x4;
const READ_CONTROL: u32 = 0x20000;
const BACKUP_SEMANTICS: u32 = 0x02000000;
const OPEN_REPARSE_POINT: u32 = 0x00200000;
const UNSAFE_ATTRIBUTES: u32 = 0x400 | 0x1000 | 0x4000 | 0x40000 | 0x400000;
const FILE_STREAM_INFO: i32 = 7;
const SECURITY_INFO: u32 = 1 | 2 | 4; // owner, group, DACL only
#[repr(C)]
#[derive(Default)]
struct ByHandle {
    attributes: u32,
    created: [u32; 2],
    accessed: [u32; 2],
    modified: [u32; 2],
    volume: u32,
    size_hi: u32,
    size_lo: u32,
    links: u32,
    index_hi: u32,
    index_lo: u32,
}
#[repr(C)]
struct NativeTime {
    low: u32,
    high: u32,
}
#[repr(C)]
struct BasicInfo {
    created: i64,
    accessed: i64,
    modified: i64,
    changed: i64,
    attributes: u32,
    _padding: u32,
}
impl From<u64> for NativeTime {
    fn from(v: u64) -> Self {
        Self {
            low: v as u32,
            high: (v >> 32) as u32,
        }
    }
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetFileInformationByHandleEx(
        handle: *mut c_void,
        class: i32,
        buffer: *mut c_void,
        size: u32,
    ) -> i32;
    fn GetFileInformationByHandle(handle: *mut c_void, info: *mut ByHandle) -> i32;
    fn SetFileInformationByHandle(
        handle: *mut c_void,
        class: i32,
        buffer: *const c_void,
        size: u32,
    ) -> i32;
    fn SetFileTime(
        handle: *mut c_void,
        created: *const NativeTime,
        accessed: *const NativeTime,
        modified: *const NativeTime,
    ) -> i32;
    fn MoveFileExW(source: *const u16, destination: *const u16, flags: u32) -> i32;
    fn LocalFree(memory: *mut c_void) -> *mut c_void;
    fn DeviceIoControl(
        handle: *mut c_void,
        code: u32,
        input: *const c_void,
        input_size: u32,
        output: *mut c_void,
        output_size: u32,
        returned: *mut u32,
        overlapped: *mut c_void,
    ) -> i32;
}
#[link(name = "advapi32")]
unsafe extern "system" {
    fn GetSecurityInfo(
        handle: *mut c_void,
        object_type: i32,
        security_info: u32,
        owner: *mut *mut c_void,
        group: *mut *mut c_void,
        dacl: *mut *mut c_void,
        sacl: *mut *mut c_void,
        descriptor: *mut *mut c_void,
    ) -> u32;
    fn GetSecurityDescriptorControl(
        descriptor: *const c_void,
        control: *mut u16,
        revision: *mut u32,
    ) -> i32;
    fn GetSecurityDescriptorLength(descriptor: *const c_void) -> u32;
    fn ConvertSecurityDescriptorToStringSecurityDescriptorW(
        descriptor: *const c_void,
        revision: u32,
        security_info: u32,
        string: *mut *mut u16,
        len: *mut u32,
    ) -> i32;
}
struct LocalAllocation(*mut c_void);
impl Drop for LocalAllocation {
    fn drop(&mut self) {
        if !self.0.is_null() {
            /* SAFETY: owned LocalAlloc-compatible pointer from Win32. */
            unsafe {
                LocalFree(self.0);
            }
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileIdentity {
    pub volume_serial: u32,
    pub file_index: u64,
    pub links: u32,
    pub attributes: u32,
}

pub fn open_metadata(path: &Path, security: bool) -> io::Result<File> {
    let file = OpenOptions::new()
        .access_mode(READ_ATTRIBUTES | if security { READ_CONTROL } else { 0 })
        .share_mode(7)
        .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
        .open(path)?;
    check_file(&file)?;
    Ok(file)
}
/// Hold a local directory handle without sharing write or delete access. Intended
/// to narrow rename/reparse races in an explicitly approved current-user merge.
/// Fails closed when existing sharing is incompatible. Native testing required.
pub fn open_directory_guard(path: &Path) -> io::Result<File> {
    open_guard_with_access(path, READ_ATTRIBUTES, SHARE_READ)
}

/// Require FILE_LIST_DIRECTORY on the same ordinary directory handle used to
/// identify the source. Opening it does not enumerate children or read files.
pub fn open_directory_list_guard(path: &Path) -> io::Result<File> {
    open_guard_with_access(path, READ_ATTRIBUTES | LIST_DIRECTORY, SHARE_READ)
}

/// Check child-creation rights on an existing directory without creating a
/// probe file or folder. Permit write sharing for concurrent rights checks;
/// delete sharing remains denied while this handle is held.
pub fn open_destination_creation_guard(path: &Path) -> io::Result<File> {
    open_guard_with_access(
        path,
        READ_ATTRIBUTES | ADD_FILE | ADD_SUBDIRECTORY,
        SHARE_READ | SHARE_WRITE,
    )
}

/// Check the rights needed to list a flat repository store directory and add
/// an object or manifest file. Opening the directory publishes nothing.
pub fn open_repository_publication_guard(path: &Path) -> io::Result<File> {
    open_guard_with_access(
        path,
        READ_ATTRIBUTES | LIST_DIRECTORY | ADD_FILE,
        SHARE_READ | SHARE_WRITE,
    )
}

fn open_guard_with_access(path: &Path, access: u32, share: u32) -> io::Result<File> {
    let file = OpenOptions::new()
        .access_mode(access)
        .share_mode(share)
        .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
        .open(path)?;
    check_file(&file)?;
    if !file.metadata()?.is_dir() {
        return Err(io::Error::other("Expected ordinary directory"));
    }
    Ok(file)
}
pub fn open_content(path: &Path) -> io::Result<File> {
    // Deny new write/delete sharing while this handle remains open. Not a VSS snapshot.
    let file = OpenOptions::new()
        .read(true)
        .share_mode(1)
        .custom_flags(OPEN_REPARSE_POINT)
        .open(path)?;
    check_file(&file)?;
    Ok(file)
}
/// Acquire a file-content handle without sharing data access, writes or deletes.
pub fn open_exclusive_content(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .share_mode(0)
        .custom_flags(OPEN_REPARSE_POINT)
        .open(path)?;
    check_file(&file)?;
    if !file.metadata()?.is_file() {
        return Err(super::invalid());
    }
    Ok(file)
}

fn check_file(file: &File) -> io::Result<()> {
    if file.metadata()?.file_attributes() & UNSAFE_ATTRIBUTES != 0 {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "reparse, offline or encrypted entry refused",
        ));
    }
    Ok(())
}
fn identity(file: &File) -> io::Result<FileIdentity> {
    let mut info = ByHandle::default();
    // SAFETY: valid File handle and writable correctly laid out fixed size struct.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if info.links == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid link count",
        ));
    }
    Ok(FileIdentity {
        volume_serial: info.volume,
        file_index: ((info.index_hi as u64) << 32) | info.index_lo as u64,
        links: info.links,
        attributes: info.attributes,
    })
}
fn streams(file: &File) -> io::Result<Vec<Stream>> {
    let mut capacity = 4096usize;
    loop {
        // FILE_STREAM_INFO requires 8-byte alignment; initialized u64 allocation.
        let mut storage = vec![0u64; capacity / 8];
        // SAFETY: live handle, aligned writable initialized capacity, bounded u32 size.
        let ok = unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                FILE_STREAM_INFO,
                storage.as_mut_ptr().cast(),
                capacity as u32,
            )
        };
        if ok != 0 {
            // SAFETY: byte view is within initialized allocation; only read during parse.
            return parse_streams(unsafe {
                std::slice::from_raw_parts(storage.as_ptr().cast::<u8>(), capacity)
            });
        }
        let err = io::Error::last_os_error();
        match err.raw_os_error() {
            Some(38) => return Ok(vec![]), // ERROR_HANDLE_EOF: no streams reported
            Some(122 | 234) if capacity < MAX_BUFFER => capacity = (capacity * 2).min(MAX_BUFFER),
            _ => return Err(err),
        }
    }
}
pub fn inspect(file: &File) -> io::Result<(FileIdentity, Vec<Stream>)> {
    check_file(file)?;
    Ok((identity(file)?, streams(file)?))
}
/// Read an OS-owned self-relative owner/group/DACL descriptor. Never accepts
/// an archive pointer or writes security information. No SACL requested.
pub fn security_descriptor(file: &File) -> io::Result<Vec<u8>> {
    check_file(file)?;
    let mut sd = LocalAllocation(ptr::null_mut());
    // SAFETY: valid handle and owned output, LocalFree on drop.
    let code = unsafe {
        GetSecurityInfo(
            file.as_raw_handle(),
            1,
            SECURITY_INFO,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            &mut sd.0,
        )
    };
    if code != 0 {
        return Err(io::Error::from_raw_os_error(code as i32));
    }
    if sd.0.is_null() {
        return Err(super::invalid());
    }
    let mut control = 0u16;
    let mut revision = 0u32;
    // SAFETY: descriptor is returned by Win32, not attacker-supplied bytes.
    if unsafe { GetSecurityDescriptorControl(sd.0, &mut control, &mut revision) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if revision != 1 || control & 0x8000 == 0 {
        return Err(super::invalid());
    }
    let n = unsafe { GetSecurityDescriptorLength(sd.0) } as usize;
    if !(20..=65536).contains(&n) {
        return Err(super::invalid());
    }
    // SAFETY: self-relative descriptor is a contiguous OS allocation of this length.
    Ok(unsafe { std::slice::from_raw_parts(sd.0.cast::<u8>(), n) }.to_vec())
}

/// Owner, group and DACL SDDL. SACL, integrity labels and complete backup security
/// semantics are deliberately excluded. Caller must not log or transmit it implicitly.
pub fn security_sddl(file: &File) -> io::Result<String> {
    check_file(file)?;
    let mut sd = LocalAllocation(ptr::null_mut());
    // SAFETY: descriptor output is owned by us and released with LocalFree. Optional outputs omitted.
    let code = unsafe {
        GetSecurityInfo(
            file.as_raw_handle(),
            1,
            SECURITY_INFO,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            &mut sd.0,
        )
    };
    if code != 0 {
        return Err(io::Error::from_raw_os_error(code as i32));
    }
    if sd.0.is_null() {
        return Err(super::invalid());
    }
    let mut text = ptr::null_mut();
    let mut len = 0u32;
    // SAFETY: live security descriptor and valid output pointers.
    let ok = unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            sd.0,
            1,
            SECURITY_INFO,
            &mut text,
            &mut len,
        )
    };
    let _owned = LocalAllocation(text.cast());
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    if text.is_null() || len == 0 || len > 32768 {
        return Err(super::invalid());
    }
    // SAFETY: Win32 returns len UTF-16 code units including NUL on success.
    let words = unsafe { std::slice::from_raw_parts(text, len as usize) };
    let body = words.strip_suffix(&[0]).ok_or_else(super::invalid)?;
    String::from_utf16(body).map_err(|_| super::invalid())
}

/// Apply creation and last-write times to one ordinary entry. No access-time,
/// ACL or attribute changes. Caller must ensure a trusted dedicated restore tree.
pub fn set_basic_times(
    path: &Path,
    created: u64,
    modified: u64,
    directory: bool,
) -> io::Result<()> {
    set_basic_times_with_streams(path, created, modified, directory, &[])
}
pub fn set_basic_times_with_streams(
    path: &Path,
    created: u64,
    modified: u64,
    directory: bool,
    expected: &[(String, u64)],
) -> io::Result<()> {
    if !super::valid_filetime(created) || !super::valid_filetime(modified) {
        return Err(super::invalid());
    }
    let file = OpenOptions::new()
        .access_mode(READ_ATTRIBUTES | 0x100)
        .share_mode(1)
        .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
        .open(path)?;
    check_file(&file)?;
    if file.metadata()?.is_dir() != directory
        || (!directory && identity(&file)?.links != 1)
        || !super::match_named_streams(&streams(&file)?, expected)
    {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "unsafe timestamp target",
        ));
    }
    let c = NativeTime::from(created);
    let m = NativeTime::from(modified);
    // SAFETY: live handle with FILE_WRITE_ATTRIBUTES; valid FILETIME pointers;
    // null last-access pointer explicitly leaves last-access time unchanged.
    if unsafe { SetFileTime(file.as_raw_handle(), &c, ptr::null(), &m) } == 0 {
        return Err(io::Error::last_os_error());
    }
    drop(file);
    // Some filesystems round values; require exact readback after closing writer.
    let file = open_metadata(path, false)?;
    let observed = file.metadata()?;
    if observed.is_dir() != directory
        || observed.creation_time() != created
        || observed.last_write_time() != modified
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "timestamp readback mismatch",
        ));
    }
    Ok(())
}

/// Set ordinary regular-file NTFS compression on a newly restored, trusted file.
/// Callers must own the destination; never invoke on existing live profile files.
/// No named streams, hard links, sparse files, or reparse points are accepted.
pub fn set_file_compression(path: &Path, wanted: bool) -> io::Result<()> {
    set_file_compression_checked(path, wanted, None)
}

pub fn set_file_compression_owned(
    path: &Path,
    wanted: bool,
    owned: &FileIdentity,
) -> io::Result<()> {
    set_file_compression_checked(path, wanted, Some(owned))
}

fn set_file_compression_checked(
    path: &Path,
    wanted: bool,
    owned: Option<&FileIdentity>,
) -> io::Result<()> {
    const COMPRESSED: u32 = 0x800;
    const SPARSE: u32 = 0x200;
    let f = OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .custom_flags(OPEN_REPARSE_POINT)
        .open(path)?;
    let before = f.metadata()?;
    let (id, listed) = inspect(&f)?;
    if !before.is_file()
        || id.links != 1
        || owned.is_some_and(|expected| *expected != id)
        || id.attributes & SPARSE != 0
        || super::has_extra_streams(&listed)
    {
        return Err(super::invalid());
    }
    if (id.attributes & COMPRESSED != 0) != wanted {
        write_compression(&f, wanted)?;
        f.sync_all()?;
    }
    let (after, streams) = inspect(&f)?;
    if after.volume_serial != id.volume_serial
        || after.file_index != id.file_index
        || after.links != 1
        || after.attributes & SPARSE != 0
        || (after.attributes & COMPRESSED != 0) != wanted
        || super::has_extra_streams(&streams)
        || f.metadata()?.len() != before.len()
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "compression state or file identity changed",
        ));
    }
    drop(f);
    let f = open_metadata(path, false)?;
    let (after, streams) = inspect(&f)?;
    if after.volume_serial != id.volume_serial
        || after.file_index != id.file_index
        || after.links != 1
        || after.attributes & SPARSE != 0
        || (after.attributes & COMPRESSED != 0) != wanted
        || super::has_extra_streams(&streams)
        || f.metadata()?.len() != before.len()
    {
        return Err(super::invalid());
    }
    Ok(())
}

/// Change only the compression inheritance flag of a verified ordinary directory.
pub fn set_directory_compression_owned(
    path: &Path,
    wanted: bool,
    approved: &FileIdentity,
) -> io::Result<()> {
    const COMPRESSED: u32 = 0x800;
    const SPARSE: u32 = 0x200;
    let directory = OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
        .open(path)?;
    let (before, listed) = inspect(&directory)?;
    if before != *approved
        || !directory.metadata()?.is_dir()
        || before.attributes & SPARSE != 0
        || super::has_extra_streams(&listed)
    {
        return Err(super::invalid());
    }
    if (before.attributes & COMPRESSED != 0) != wanted {
        write_compression(&directory, wanted)?;
    }
    let verify = |file: &File| -> io::Result<()> {
        let (after, listed) = inspect(file)?;
        if (after.volume_serial, after.file_index) != (before.volume_serial, before.file_index)
            || !file.metadata()?.is_dir()
            || after.attributes & SPARSE != 0
            || (after.attributes & COMPRESSED != 0) != wanted
            || super::has_extra_streams(&listed)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Directory compression readback differs",
            ));
        }
        Ok(())
    };
    verify(&directory)?;
    drop(directory);
    verify(&open_metadata(path, false)?)
}

/// Clear the compression a newly created, still empty named data stream inherits from a
/// compressed parent directory. Captured named streams are never compressed, so a restored
/// stream must not be either. The stream attributes are read back after the change.
pub fn clear_inherited_stream_compression(stream: &File) -> io::Result<()> {
    const COMPRESSED: u32 = 0x800;
    if stream.metadata()?.len() != 0 {
        return Err(super::invalid());
    }
    if inspect(stream)?.0.attributes & COMPRESSED == 0 {
        return Ok(());
    }
    write_compression(stream, false)?;
    if inspect(stream)?.0.attributes & COMPRESSED != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "stream compression readback mismatch",
        ));
    }
    Ok(())
}

fn write_compression(file: &File, wanted: bool) -> io::Result<()> {
    const FSCTL_SET_COMPRESSION: u32 = 0x0009_C040;
    let format: u16 = u16::from(wanted);
    let mut returned = 0u32;
    // SAFETY: the synchronous request uses a live handle and a two-byte input.
    if unsafe {
        DeviceIoControl(
            file.as_raw_handle(),
            FSCTL_SET_COMPRESSION,
            (&format as *const u16).cast(),
            2,
            ptr::null_mut(),
            0,
            &mut returned,
            ptr::null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// The OS-reported allocated intervals of the unnamed sparse data stream.
/// Canonicalized to nonadjacent [start,end) ranges inside logical EOF.
/// Read-only for both singly linked files and authenticated hard-link members.
/// Bounded query: fragmentation beyond the limit is rejected, not truncated.
pub fn sparse_ranges(file: &File) -> io::Result<Vec<[u64; 2]>> {
    const QUERY: u32 = 0x0009_40CF;
    const LIMIT: usize = 4096;
    // The query covers only the unnamed data stream of this handle, so named streams cannot affect it.
    let (id, _) = inspect(file)?;
    let m = file.metadata()?;
    if !m.is_file()
        || id.attributes & 0x200 == 0
        || id.attributes & 0x800 != 0
        || m.len() > i64::MAX as u64
    {
        return Err(super::invalid());
    }
    let length = m.len();
    if length == 0 {
        return Ok(vec![]);
    }
    // FILE_ALLOCATED_RANGE_BUFFER: signed 64-bit offset, length, native alignment.
    let input = [0i64, length as i64];
    let mut result = vec![[0i64; 2]; LIMIT];
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            file.as_raw_handle(),
            QUERY,
            input.as_ptr().cast(),
            16,
            result.as_mut_ptr().cast(),
            (LIMIT * 16) as u32,
            &mut returned,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    } // including ERROR_MORE_DATA
    if !returned.is_multiple_of(16) || returned as usize > LIMIT * 16 {
        return Err(super::invalid());
    }
    let mut out: Vec<[u64; 2]> = Vec::new();
    for [start, len] in result.into_iter().take(returned as usize / 16) {
        if start < 0 || len <= 0 {
            return Err(super::invalid());
        }
        let start = start as u64;
        let end = start
            .checked_add(len as u64)
            .ok_or_else(super::invalid)?
            .min(length);
        if start >= end {
            return Err(super::invalid());
        }
        if let Some(last) = out.last_mut() {
            if start < last[1] {
                return Err(super::invalid());
            }
            if start == last[1] {
                last[1] = end;
                continue;
            }
        }
        out.push([start, end]);
    }
    if inspect(file)?.0 != id || file.metadata()?.len() != length {
        return Err(super::invalid());
    }
    Ok(out)
}
/// Reproduce an authenticated allocation map on an already verified, newly
/// recovered ordinary file. Check every proposed hole for zero bytes through
/// the same exclusive handle BEFORE changing any allocation or sparse flag.
/// No source files, named streams, compression or linked files are accepted.
pub fn restore_sparse_ranges(path: &Path, length: u64, ranges: &[[u64; 2]]) -> io::Result<()> {
    restore_sparse_ranges_checked(path, length, ranges, None)
}

pub fn restore_sparse_ranges_owned(
    path: &Path,
    length: u64,
    ranges: &[[u64; 2]],
    owned: &FileIdentity,
) -> io::Result<()> {
    restore_sparse_ranges_checked(path, length, ranges, Some(owned))
}

/// Name and size of every stream except the unnamed data stream, for before/after comparison.
fn named_stream_signature(streams: &[Stream]) -> Vec<(String, u64)> {
    let mut out: Vec<_> = streams
        .iter()
        .filter(|s| !s.name.eq_ignore_ascii_case("::$DATA"))
        .map(|s| (s.name.to_uppercase(), s.size))
        .collect();
    out.sort();
    out
}

fn restore_sparse_ranges_checked(
    path: &Path,
    length: u64,
    ranges: &[[u64; 2]],
    owned: Option<&FileIdentity>,
) -> io::Result<()> {
    use std::io::{Read, Seek, SeekFrom};
    const SET_SPARSE: u32 = 0x0009_00C4;
    const ZERO_DATA: u32 = 0x0009_80C8;
    if length > i64::MAX as u64 || ranges.len() > 4096 {
        return Err(super::invalid());
    }
    let mut previous: Option<u64> = None;
    for &[start, end] in ranges {
        if start >= end || end > length || previous.is_some_and(|v| v >= start) {
            return Err(super::invalid());
        }
        previous = Some(end);
    }
    let mut f = OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .custom_flags(OPEN_REPARSE_POINT)
        .open(path)?;
    let (id, listed) = inspect(&f)?;
    if !f.metadata()?.is_file()
        || f.metadata()?.len() != length
        || id.links != 1
        || owned.is_some_and(|expected| *expected != id)
        || id.attributes & 0x800 != 0
    {
        return Err(super::invalid());
    }
    let mut holes = Vec::new();
    let mut cursor = 0u64;
    for &[start, end] in ranges {
        if cursor < start {
            holes.push([cursor, start]);
        }
        cursor = end;
    }
    if cursor < length {
        holes.push([cursor, length]);
    }
    let mut buf = [0u8; 65536];
    for &[start, end] in &holes {
        f.seek(SeekFrom::Start(start))?;
        let mut remaining = end - start;
        while remaining > 0 {
            let n = remaining.min(buf.len() as u64) as usize;
            f.read_exact(&mut buf[..n])?;
            if buf[..n].iter().any(|v| *v != 0) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "nonzero data in archived sparse hole",
                ));
            }
            remaining -= n as u64;
        }
    }
    if inspect(&f)?.0 != id || f.metadata()?.len() != length {
        return Err(super::invalid());
    }
    let mut returned = 0u32;
    if id.attributes & 0x200 == 0
        && unsafe {
            DeviceIoControl(
                f.as_raw_handle(),
                SET_SPARSE,
                ptr::null(),
                0,
                ptr::null_mut(),
                0,
                &mut returned,
                ptr::null_mut(),
            )
        } == 0
    {
        return Err(io::Error::last_os_error());
    }
    for [start, end] in holes {
        let input = [start as i64, end as i64];
        if unsafe {
            DeviceIoControl(
                f.as_raw_handle(),
                ZERO_DATA,
                input.as_ptr().cast(),
                16,
                ptr::null_mut(),
                0,
                &mut returned,
                ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    f.sync_all()?;
    let (after, after_streams) = inspect(&f)?;
    // Only the unnamed stream may change; every named stream must keep its name and size.
    if after.volume_serial != id.volume_serial
        || after.file_index != id.file_index
        || f.metadata()?.len() != length
        || named_stream_signature(&after_streams) != named_stream_signature(&listed)
        || sparse_ranges(&f)?.as_slice() != ranges
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "sparse allocation readback differs (destination allocation granularity may differ)",
        ));
    }
    Ok(())
}

/// Set only allowlisted basic attributes and two timestamps on a trusted ordinary entry.
/// FileBasicInfo treats zero flags as unchanged, so use NORMAL to clear the mask.
/// Do not rewrite unsupported destination attributes. Compression, where supported,
// is set separately by the restore engine; verify it remains unchanged.
pub fn set_basic_metadata(
    path: &Path,
    created: u64,
    modified: u64,
    attributes: u32,
    directory: bool,
) -> io::Result<()> {
    set_basic_metadata_with_streams(path, created, modified, attributes, directory, &[])
}
pub fn set_basic_metadata_with_streams(
    path: &Path,
    created: u64,
    modified: u64,
    attributes: u32,
    directory: bool,
    expected: &[(String, u64)],
) -> io::Result<()> {
    write_basic_metadata(
        path, created, modified, attributes, directory, expected, None,
    )
}

/// Restore shared metadata only on a group whose approved output names have
/// already been verified to account for every link. Check identity again on
/// the actual write handle, and require the approved stream listing.
pub fn set_linked_basic_metadata(
    path: &Path,
    created: u64,
    modified: u64,
    attributes: u32,
    streams: &[(String, u64)],
    approved: &FileIdentity,
) -> io::Result<()> {
    write_basic_metadata(
        path,
        created,
        modified,
        attributes,
        false,
        streams,
        Some(approved),
    )
}

fn write_basic_metadata(
    path: &Path,
    created: u64,
    modified: u64,
    attributes: u32,
    directory: bool,
    expected: &[(String, u64)],
    linked: Option<&FileIdentity>,
) -> io::Result<()> {
    use super::{BASIC_ATTRIBUTE_MASK, valid_basic_attributes};
    if !super::valid_filetime(created)
        || !super::valid_filetime(modified)
        || !valid_basic_attributes(attributes)
    {
        return Err(super::invalid());
    }
    let file = OpenOptions::new()
        .access_mode(READ_ATTRIBUTES | 0x100)
        .share_mode(1)
        .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
        .open(path)?;
    check_file(&file)?;
    let before = file.metadata()?;
    if !directory {
        let id = identity(&file)?;
        match linked {
            Some(approved) if id == *approved && id.attributes & 0xa00 != 0xa00 => {}
            None if id.links == 1 => {}
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "Unexpected metadata target identity or links",
                ));
            }
        }
    }
    if before.is_dir() != directory
        || !super::match_named_streams(&streams(&file)?, expected)
        || before.file_attributes()
            & !(BASIC_ATTRIBUTE_MASK | 0x10 | 0x80 | if directory { 0x800 } else { 0xa00 })
            != 0
    {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "unsupported basic metadata destination",
        ));
    }
    let data = BasicInfo {
        created: created as i64,
        accessed: 0,
        modified: modified as i64,
        changed: 0,
        attributes: if attributes == 0 { 0x80 } else { attributes },
        _padding: 0,
    };
    // SAFETY: valid FileBasicInfo ABI, live file handle with FILE_WRITE_ATTRIBUTES.
    if unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            0,
            (&data as *const BasicInfo).cast(),
            std::mem::size_of::<BasicInfo>() as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    drop(file);
    let file = open_metadata(path, false)?;
    let after = file.metadata()?;
    if let Some(approved) = linked {
        let id = identity(&file)?;
        if (id.volume_serial, id.file_index, id.links)
            != (approved.volume_serial, approved.file_index, approved.links)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Linked metadata target identity changed",
            ));
        }
    }
    if after.is_dir() != directory
        || after.creation_time() != created
        || after.last_write_time() != modified
        || after.file_attributes() & BASIC_ATTRIBUTE_MASK != attributes
        || (after.file_attributes() ^ before.file_attributes()) & 0xa00 != 0
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "basic metadata readback mismatch",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn basic_attributes_readonly_and_clear() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fixture.txt");
        fs::write(&path, b"data").unwrap();
        let a = 133_900_000_000_000_001;
        let b = a + 100;
        set_basic_metadata(&path, a, b, 1 | 0x2000, false).unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().file_attributes() & super::super::BASIC_ATTRIBUTE_MASK,
            1 | 0x2000
        );
        assert!(set_basic_metadata(&path, a, b, 0x400, false).is_err());
        set_basic_metadata(&path, a, b, 0, false).unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().file_attributes() & super::super::BASIC_ATTRIBUTE_MASK,
            0
        );
        assert_eq!(fs::read(&path).unwrap(), b"data");
    }
    #[test]
    fn native_streams_and_hardlinks() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file.txt");
        fs::write(&path, b"base").unwrap();
        let ads = dir.path().join("file.txt:extra");
        fs::write(&ads, b"extra").unwrap();
        fs::hard_link(&path, dir.path().join("link.txt")).unwrap();
        let file = open_metadata(&path, true).unwrap();
        let (id, streams) = inspect(&file).unwrap();
        assert_eq!(id.links, 2);
        assert!(super::super::has_extra_streams(&streams));
        assert!(security_sddl(&file).unwrap().contains("D:"));
    }
    #[test]
    fn inherited_stream_compression_is_cleared_only_while_empty() {
        use std::io::Write;
        const COMPRESSED: u32 = 0x800;
        let dir = tempfile::tempdir().unwrap();
        let packed = dir.path().join("packed");
        fs::create_dir(&packed).unwrap();
        let approved = inspect(&open_metadata(&packed, false).unwrap()).unwrap().0;
        set_directory_compression_owned(&packed, true, &approved).unwrap();
        fs::write(packed.join("file.txt"), b"base").unwrap();
        let create = |name: &str| {
            OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(packed.join(name))
                .unwrap()
        };
        let empty = create("file.txt:empty");
        assert_ne!(
            inspect(&empty).unwrap().0.attributes & COMPRESSED,
            0,
            "new stream inherits directory compression"
        );
        clear_inherited_stream_compression(&empty).unwrap();
        assert_eq!(inspect(&empty).unwrap().0.attributes & COMPRESSED, 0);
        let mut filled = create("file.txt:filled");
        filled.write_all(b"data").unwrap();
        assert!(clear_inherited_stream_compression(&filled).is_err());
        assert_ne!(inspect(&filled).unwrap().0.attributes & COMPRESSED, 0);
    }
}

#[cfg(test)]
mod dacl_lab {
    use super::*;
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
            text: *const u16,
            revision: u32,
            descriptor: *mut *mut c_void,
            size: *mut u32,
        ) -> i32;
        fn GetSecurityDescriptorDacl(
            descriptor: *const c_void,
            present: *mut i32,
            acl: *mut *mut c_void,
            defaulted: *mut i32,
        ) -> i32;
        fn SetSecurityInfo(
            handle: *mut c_void,
            object_type: i32,
            security_info: u32,
            owner: *mut c_void,
            group: *mut c_void,
            dacl: *mut c_void,
            sacl: *mut c_void,
        ) -> u32;
    }
    fn fixture_descriptor(text: &str) -> io::Result<LocalAllocation> {
        let wide: Vec<_> = text.encode_utf16().chain([0]).collect();
        let mut out = LocalAllocation(ptr::null_mut());
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide.as_ptr(),
                1,
                &mut out.0,
                ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        if out.0.is_null() {
            return Err(super::super::invalid());
        }
        Ok(out)
    }
    fn dacl(sd: *const c_void) -> io::Result<*mut c_void> {
        let mut present = 0;
        let mut defaulted = 0;
        let mut acl = ptr::null_mut();
        if unsafe { GetSecurityDescriptorDacl(sd, &mut present, &mut acl, &mut defaulted) } == 0 {
            return Err(io::Error::last_os_error());
        }
        if present == 0 || acl.is_null() {
            return Err(super::super::invalid());
        }
        Ok(acl)
    }
    fn bytes(acl: *mut c_void) -> io::Result<Vec<u8>> {
        // Only ACLs returned by Win32 from OS-owned descriptors enter this test.
        let head = unsafe { std::slice::from_raw_parts(acl.cast::<u8>(), 8) };
        let len = u16::from_le_bytes([head[2], head[3]]) as usize;
        if len < 8 {
            return Err(super::super::invalid());
        }
        Ok(unsafe { std::slice::from_raw_parts(acl.cast::<u8>(), len) }.to_vec())
    }
    #[test]
    fn protected_dacl_on_fresh_synthetic_file() -> io::Result<()> {
        let t = tempfile::tempdir()?;
        let path = t.path().join("dacl-fixture.txt");
        let current = crate::current_identity()?;
        // Fixed safe fixture, no archive/user supplied ACL. Keep current token
        // user and SYSTEM full control so the temporary file remains deletable.
        if !current.sid.starts_with("S-1-")
            || !current.sid[4..]
                .bytes()
                .all(|c| c.is_ascii_digit() || c == b'-')
        {
            return Err(super::super::invalid());
        }
        let expected = fixture_descriptor(&format!("D:P(A;;FA;;;{})(A;;FA;;;SY)", current.sid))?;
        let acl = dacl(expected.0)?;
        let file = OpenOptions::new()
            .access_mode(READ_ATTRIBUTES | READ_CONTROL | 0x40000 | 0x40000000)
            .share_mode(1)
            .create_new(true)
            .write(true)
            .custom_flags(OPEN_REPARSE_POINT)
            .open(&path)?;
        check_file(&file)?;
        if file.metadata()?.is_dir() || identity(&file)?.links != 1 {
            return Err(super::super::invalid());
        }
        // SAFETY: freshly created synthetic file, live handle with WRITE_DAC,
        // non-null ACL returned by Win32, only DACL and protection flag set.
        let code = unsafe {
            SetSecurityInfo(
                file.as_raw_handle(),
                1,
                0x80000004,
                ptr::null_mut(),
                ptr::null_mut(),
                acl,
                ptr::null_mut(),
            )
        };
        if code != 0 {
            return Err(io::Error::from_raw_os_error(code as i32));
        }
        let mut observed = LocalAllocation(ptr::null_mut());
        let code = unsafe {
            GetSecurityInfo(
                file.as_raw_handle(),
                1,
                4,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                &mut observed.0,
            )
        };
        if code != 0 {
            return Err(io::Error::from_raw_os_error(code as i32));
        }
        if observed.0.is_null() {
            return Err(super::super::invalid());
        }
        let mut control = 0;
        let mut revision = 0;
        if unsafe { GetSecurityDescriptorControl(observed.0, &mut control, &mut revision) } == 0 {
            return Err(io::Error::last_os_error());
        }
        assert_eq!(revision, 1);
        assert_ne!(control & 0x1000, 0);
        assert_eq!(bytes(dacl(observed.0)?)?, bytes(acl)?);
        drop(file);
        Ok(())
    }
}

#[cfg(test)]
mod compression_tests {
    use super::*;
    use std::fs;
    #[test]
    fn compression_roundtrip_preserves_file_and_rejects_aliases() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("ordinary.bin");
        let payload = vec![42; 131072];
        fs::write(&p, &payload).unwrap();
        set_file_compression(&p, true).unwrap();
        assert_ne!(fs::metadata(&p).unwrap().file_attributes() & 0x800, 0);
        set_file_compression(&p, false).unwrap();
        assert_eq!(fs::metadata(&p).unwrap().file_attributes() & 0x800, 0);
        assert_eq!(fs::read(&p).unwrap(), payload);
        let alias = tmp.path().join("alias.bin");
        fs::hard_link(&p, &alias).unwrap();
        assert!(set_file_compression(&p, true).is_err());
        fs::remove_file(alias).unwrap();
        let mut ads = p.as_os_str().to_os_string();
        ads.push(":fixture:$DATA");
        fs::write(std::path::PathBuf::from(ads), b"test").unwrap();
        assert!(set_file_compression(&p, true).is_err());
    }
}

/// Request write-through publication of a completed sibling file. Requires an
/// ordinary trusted parent and a staging file already flushed by the caller.
pub fn publish_flushed_file(stage: &Path, destination: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    if !stage.is_absolute()
        || !destination.is_absolute()
        || stage.parent() != destination.parent()
        || stage == destination
        || stage.file_name().is_none()
        || destination.file_name().is_none()
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected distinct absolute sibling paths",
        ));
    }
    let encode = |path: &Path| -> io::Result<Vec<u16>> {
        let mut name: Vec<u16> = path.as_os_str().encode_wide().collect();
        if name.len() >= 32767 || name.contains(&0) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Invalid publication path",
            ));
        }
        name.push(0);
        Ok(name)
    };
    let source = encode(stage)?;
    let target = encode(destination)?;
    const MOVEFILE_WRITE_THROUGH: u32 = 8;
    // SAFETY: both paths are bounded, NUL-terminated and live through the call.
    // No replace flag or cross-volume copy flag is set.
    if unsafe { MoveFileExW(source.as_ptr(), target.as_ptr(), MOVEFILE_WRITE_THROUGH) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

// Rename an explicitly owned stage by handle, never replace the target. The
// caller must pin the common parent and must already have verified content.
// A matching identity is necessary, but is not protection against a hostile
// concurrent writer between the caller's content check and this open.
#[repr(C)]
struct RenameInfo {
    replace: u32,
    root: *mut c_void,
    name_bytes: u32,
    name: [u16; 1],
}
fn stage_handle(path: &Path, expected: &FileIdentity) -> io::Result<File> {
    let f = OpenOptions::new()
        .access_mode(READ_ATTRIBUTES | 0x10000)
        .share_mode(1)
        .custom_flags(OPEN_REPARSE_POINT)
        .open(path)?;
    check_file(&f)?;
    let id = identity(&f)?;
    if !f.metadata()?.is_file()
        || id.links != 1
        || id.volume_serial != expected.volume_serial
        || id.file_index != expected.file_index
    {
        return Err(io::Error::other("Stage identity changed; leave untouched"));
    }
    Ok(f)
}
pub fn publish_owned_stage(
    stage: &Path,
    dest: &Path,
    expected: &FileIdentity,
    modified: std::time::SystemTime,
) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    if !stage.is_absolute()
        || !dest.is_absolute()
        || stage.parent() != dest.parent()
        || stage == dest
        || dest.file_name().is_none()
    {
        return Err(io::Error::other(
            "Same-parent absolute stage publication required",
        ));
    }
    let f = stage_handle(stage, expected)?;
    if identity(&f)? != *expected || f.metadata()?.modified()? != modified {
        return Err(io::Error::other(
            "Verified stage changed before publication",
        ));
    }
    let name: Vec<u16> = dest.as_os_str().encode_wide().collect();
    if name.is_empty() || name.len() > 32767 || name.contains(&0) {
        return Err(io::Error::other("Invalid publication name"));
    }
    let offset = std::mem::offset_of!(RenameInfo, name);
    let size = (offset + (name.len() + 1) * 2).max(std::mem::size_of::<RenameInfo>());
    let mut data = vec![0u64; size.div_ceil(8)];
    // SAFETY: aligned initialized allocation, valid fixed header and bounded UTF-16 payload.
    // Zero initialization sets ReplaceIfExists=FALSE and RootDirectory=NULL.
    unsafe {
        let header = data.as_mut_ptr().cast::<RenameInfo>();
        (*header).name_bytes = (name.len() * 2) as u32;
        ptr::copy_nonoverlapping(
            name.as_ptr(),
            data.as_mut_ptr().cast::<u8>().add(offset).cast::<u16>(),
            name.len(),
        );
        if SetFileInformationByHandle(f.as_raw_handle(), 3, data.as_ptr().cast(), size as u32) == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    if identity(&f)? != *expected {
        return Err(io::Error::other("Published stage identity changed"));
    }
    Ok(())
}
/// Delete only the stage object this operation created. No force-clear of
/// read-only flags and no path-only fallback; a failed cleanup is reported.
pub fn discard_owned_stage(stage: &Path, expected: &FileIdentity) -> io::Result<()> {
    let f = stage_handle(stage, expected)?;
    let delete: u8 = 1; // FILE_DISPOSITION_INFO.DeleteFile is BOOLEAN.
    // SAFETY: live handle with DELETE access, one-byte initialized BOOLEAN.
    if unsafe { SetFileInformationByHandle(f.as_raw_handle(), 4, (&delete as *const u8).cast(), 1) }
        == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
#[cfg(test)]
mod stage_tests {
    use super::*;
    #[test]
    #[ignore = "requires disposable Windows local NTFS volume"]
    fn owned_stage_no_replace_manual() {
        let root = std::env::temp_dir().join(format!(
            "Migrasoft-stage-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let stage = root.join("stage");
        let dest = root.join("dest");
        std::fs::write(&stage, b"new").unwrap();
        std::fs::write(&dest, b"original").unwrap();
        let f = open_content(&stage).unwrap();
        let id = identity(&f).unwrap();
        let modified = f.metadata().unwrap().modified().unwrap();
        drop(f);
        assert!(publish_owned_stage(&stage, &dest, &id, modified).is_err());
        assert_eq!(std::fs::read(&dest).unwrap(), b"original");
        assert_eq!(std::fs::read(&stage).unwrap(), b"new");
        std::fs::remove_file(&dest).unwrap();
        publish_owned_stage(&stage, &dest, &id, modified).unwrap();
        assert!(!stage.exists());
        assert_eq!(std::fs::read(&dest).unwrap(), b"new");
        assert!(
            discard_owned_stage(
                &dest,
                &FileIdentity {
                    file_index: id.file_index ^ 1,
                    ..id.clone()
                }
            )
            .is_err()
        );
        discard_owned_stage(&dest, &id).unwrap();
        assert!(!dest.exists());
        std::fs::remove_dir(&root).unwrap();
    }
}
