//! Current-user known folder resolution using the Windows Shell API. No folder creation.
use std::{ffi::c_void, io, ptr};
#[repr(C)]
struct Guid {
    d1: u32,
    d2: u16,
    d3: u16,
    d4: [u8; 8],
}
fn guid(v: u128) -> Guid {
    Guid {
        d1: (v >> 96) as u32,
        d2: (v >> 80) as u16,
        d3: (v >> 64) as u16,
        d4: (v as u64).to_be_bytes(),
    }
}
#[link(name = "shell32")]
unsafe extern "system" {
    fn SHGetKnownFolderPath(
        id: *const Guid,
        flags: u32,
        token: *mut c_void,
        path: *mut *mut u16,
    ) -> i32;
}
#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemFree(p: *mut c_void);
}
struct ShellPath(*mut u16);
impl Drop for ShellPath {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CoTaskMemFree(self.0.cast());
            }
        }
    }
}
/// Resolves a physical known folder for the calling user, without creating it or
/// requesting the default (unredirected) location. Caller checks local path safety.
pub fn known_folder(id: u128) -> io::Result<String> {
    let mut path = ShellPath(ptr::null_mut());
    // SAFETY: valid GUID and out pointer; null token selects the calling user.
    let hr = unsafe { SHGetKnownFolderPath(&guid(id), 0x4000, ptr::null_mut(), &mut path.0) };
    if hr < 0 || path.0.is_null() {
        return Err(io::Error::other(format!(
            "Known folder unavailable (HRESULT {hr:#010x})"
        )));
    }
    // SAFETY: successful Shell API returns an allocated NUL-terminated UTF-16 string.
    // Limit scanning to the Windows extended path bound.
    let mut len = 0usize;
    while len < 32768 && unsafe { *path.0.add(len) } != 0 {
        len += 1;
    }
    if len == 0 || len == 32768 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid known folder path length",
        ));
    }
    String::from_utf16(unsafe { std::slice::from_raw_parts(path.0, len) })
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Non-Unicode known folder path"))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guid_layout() {
        let g = guid(0xB4BFCC3A_DB2C_424C_B029_7FE99A87C641);
        assert_eq!(g.d1, 0xB4BFCC3A);
        assert_eq!(g.d2, 0xDB2C);
        assert_eq!(g.d3, 0x424C);
        assert_eq!(g.d4, [0xb0, 0x29, 0x7f, 0xe9, 0x9a, 0x87, 0xc6, 0x41]);
        assert_eq!(std::mem::size_of::<Guid>(), 16);
    }
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetDriveTypeW(root: *const u16) -> u32;
}
/// Reject mapped network drives and unknown/unsupported media before probing paths.
pub fn local_drive(path: &str) -> bool {
    let b = path.as_bytes();
    if b.len() < 3 || !b[0].is_ascii_alphabetic() || b[1] != b':' || b[2] != b'\\' {
        return false;
    }
    let root = [b[0] as u16, 58, 92, 0];
    // SAFETY: NUL-terminated drive root, no output pointer.
    matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3)
}
