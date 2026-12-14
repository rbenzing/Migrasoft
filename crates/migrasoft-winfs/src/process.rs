//! Read-only process-name checks for live application adapters.
use std::{
    ffi::c_void,
    fs::File,
    io,
    os::windows::io::{AsRawHandle, FromRawHandle},
};

#[repr(C)]
struct ProcessEntry {
    size: u32,
    usage: u32,
    process: u32,
    default_heap: usize,
    module: u32,
    threads: u32,
    parent: u32,
    priority: i32,
    flags: u32,
    executable: [u16; 260],
}

#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(std::mem::size_of::<ProcessEntry>() == 568);
    assert!(std::mem::offset_of!(ProcessEntry, executable) == 44);
};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, process: u32) -> *mut c_void;
    fn Process32FirstW(snapshot: *mut c_void, entry: *mut ProcessEntry) -> i32;
    fn Process32NextW(snapshot: *mut c_void, entry: *mut ProcessEntry) -> i32;
}

pub fn vscode_running() -> io::Result<bool> {
    // SAFETY: fixed TH32CS_SNAPPROCESS flag, no process-specific handle.
    let handle = unsafe { CreateToolhelp32Snapshot(2, 0) };
    if handle as isize == -1 || handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a successful snapshot is an owned kernel handle released by CloseHandle.
    let snapshot = unsafe { File::from_raw_handle(handle) };
    let mut entry = ProcessEntry {
        size: std::mem::size_of::<ProcessEntry>() as u32,
        usage: 0,
        process: 0,
        default_heap: 0,
        module: 0,
        threads: 0,
        parent: 0,
        priority: 0,
        flags: 0,
        executable: [0; 260],
    };
    // SAFETY: live snapshot handle and initialized PROCESSENTRY32W with matching size.
    let mut available = unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) };
    while available != 0 {
        let end = entry
            .executable
            .iter()
            .position(|&word| word == 0)
            .unwrap_or(entry.executable.len());
        if String::from_utf16_lossy(&entry.executable[..end]).eq_ignore_ascii_case("Code.exe") {
            return Ok(true);
        }
        // SAFETY: the same initialized buffer and retained snapshot are valid for the next row.
        available = unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) };
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(18) {
        Ok(false)
    } else {
        Err(error)
    } // ERROR_NO_MORE_FILES
}
