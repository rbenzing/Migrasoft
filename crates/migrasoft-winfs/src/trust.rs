//! Offline Authenticode policy observation. No installer execution or trust-store changes.
use std::{
    ffi::c_void,
    fs::File,
    io,
    os::windows::{ffi::OsStrExt, io::AsRawHandle},
    path::Path,
    ptr,
};
#[repr(C)]
struct Guid {
    d1: u32,
    d2: u16,
    d3: u16,
    d4: [u8; 8],
}
const GENERIC_VERIFY_V2: Guid = Guid {
    d1: 0x00aac56b,
    d2: 0xcd44,
    d3: 0x11d0,
    d4: [0x8c, 0xc2, 0, 0xc0, 0x4f, 0xc2, 0x95, 0xee],
};
#[repr(C)]
struct FileInfo {
    size: u32,
    path: *const u16,
    file: *mut c_void,
    subject: *const Guid,
}
#[repr(C)]
struct TrustData {
    size: u32,
    policy: *mut c_void,
    sip: *mut c_void,
    ui: u32,
    revocation: u32,
    choice: u32,
    file: *mut FileInfo,
    action: u32,
    state: *mut c_void,
    url: *const u16,
    flags: u32,
    context: u32,
    signature: *mut c_void,
}
#[link(name = "wintrust")]
unsafe extern "system" {
    fn WinVerifyTrust(hwnd: *mut c_void, action: *const Guid, data: *mut TrustData) -> i32;
}
/// The caller supplies a retained read-only file handle denying write/delete sharing.
/// Only zero means the Windows policy accepted the signature; all other values are non-acceptance.
/// Cache-only retrieval may fail with unavailable revocation information. Do not retry with weaker policy.
pub fn offline_trust(path: &Path, file: &File) -> io::Result<u32> {
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    if wide.is_empty() || wide.len() > 32766 || wide.contains(&0) {
        return Err(io::Error::other("invalid trust path"));
    }
    wide.push(0);
    let mut info = FileInfo {
        size: std::mem::size_of::<FileInfo>() as u32,
        path: wide.as_ptr(),
        file: file.as_raw_handle(),
        subject: ptr::null(),
    };
    let mut data = TrustData {
        size: std::mem::size_of::<TrustData>() as u32,
        policy: ptr::null_mut(),
        sip: ptr::null_mut(),
        ui: 2,
        revocation: 1,
        choice: 1,
        file: &mut info,
        action: 1,
        state: ptr::null_mut(),
        url: ptr::null(),
        flags: 0x80 | 0x1000 | 0x2000,
        context: 0,
        signature: ptr::null_mut(),
    };
    // SAFETY: all pointers remain live through verify and close; no UI, no network retrieval requested.
    let status = unsafe { WinVerifyTrust((-1isize) as *mut c_void, &GENERIC_VERIFY_V2, &mut data) };
    data.action = 2;
    let closed = unsafe { WinVerifyTrust((-1isize) as *mut c_void, &GENERIC_VERIFY_V2, &mut data) };
    if closed != 0 {
        return Err(io::Error::other("Windows trust state cleanup failed"));
    }
    Ok(status as u32)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_x64_abi() {
        assert_eq!(std::mem::size_of::<Guid>(), 16);
        assert_eq!(std::mem::size_of::<FileInfo>(), 32);
        assert_eq!(std::mem::size_of::<TrustData>(), 88);
    }
    #[test]
    fn unsigned_file_not_accepted() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("unsigned.exe");
        std::fs::write(&p, b"not a signed executable").unwrap();
        let f = crate::open_content(&p).unwrap();
        assert_ne!(offline_trust(&p, &f).unwrap(), 0);
    }
}
