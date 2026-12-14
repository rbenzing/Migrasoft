//! Who is running the app, read from the process token: the account, its profile folder,
//! and whether it has administrator rights.
use std::{ffi::c_void, io, ptr};
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn CloseHandle(handle: *mut c_void) -> i32;
}
#[link(name = "advapi32")]
unsafe extern "system" {
    fn OpenProcessToken(process: *mut c_void, access: u32, token: *mut *mut c_void) -> i32;
    fn GetTokenInformation(
        token: *mut c_void,
        class: i32,
        info: *mut c_void,
        size: u32,
        returned: *mut u32,
    ) -> i32;
}
struct Token(*mut c_void);
impl Drop for Token {
    fn drop(&mut self) {
        // SAFETY: handle owned by successful OpenProcessToken.
        unsafe {
            CloseHandle(self.0);
        }
    }
}
fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid token information")
}
fn scalar(t: &Token, class: i32) -> io::Result<u32> {
    let mut v = 0u32;
    let mut n = 0u32;
    // SAFETY: valid token and correctly sized writable scalar output.
    if unsafe { GetTokenInformation(t.0, class, (&mut v as *mut u32).cast(), 4, &mut n) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if n != 4 {
        return Err(invalid());
    }
    Ok(v)
}
#[link(name = "userenv")]
unsafe extern "system" {
    fn GetUserProfileDirectoryW(token: *mut c_void, path: *mut u16, size: *mut u32) -> i32;
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentIdentity {
    pub sid: String,
    pub profile_path: String,
    pub elevated: bool,
}
/// Bind the profile root to the actual current process token rather than the
/// username, environment variables, or user-supplied registry SID.
pub fn current_identity() -> io::Result<CurrentIdentity> {
    let mut handle = ptr::null_mut();
    if unsafe { OpenProcessToken(GetCurrentProcess(), 8, &mut handle) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if handle.is_null() {
        return Err(invalid());
    }
    let token = Token(handle);
    let mut size = 0u32;
    if unsafe { GetTokenInformation(token.0, 1, ptr::null_mut(), 0, &mut size) } != 0
        || io::Error::last_os_error().raw_os_error() != Some(122)
        || !(16..=65536).contains(&size)
    {
        return Err(invalid());
    }
    let mut storage = vec![0usize; (size as usize).div_ceil(std::mem::size_of::<usize>())];
    let mut used = 0u32;
    if unsafe { GetTokenInformation(token.0, 1, storage.as_mut_ptr().cast(), size, &mut used) } == 0
    {
        return Err(io::Error::last_os_error());
    }
    if used > size || used < 16 {
        return Err(invalid());
    }
    // TOKEN_USER begins with SID_AND_ATTRIBUTES, whose first field is the SID pointer.
    // Validate that the entire SID is inside the initialized OS output before reading it.
    let base = storage.as_ptr() as usize;
    let sid_ptr = storage[0];
    let offset = sid_ptr.checked_sub(base).ok_or_else(invalid)?;
    let bytes = unsafe { std::slice::from_raw_parts(storage.as_ptr().cast::<u8>(), used as usize) };
    let sid = bytes.get(offset..).ok_or_else(invalid)?;
    let sid_text = parse_user_sid(sid)?;
    let mut path = [0u16; 32768];
    let mut count = path.len() as u32;
    if unsafe { GetUserProfileDirectoryW(token.0, path.as_mut_ptr(), &mut count) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if count == 0 || count as usize > path.len() {
        return Err(invalid());
    }
    let nul = path[..count as usize]
        .iter()
        .position(|&x| x == 0)
        .ok_or_else(invalid)?;
    let profile_path = String::from_utf16(&path[..nul]).map_err(|_| invalid())?;
    Ok(CurrentIdentity {
        sid: sid_text,
        profile_path,
        elevated: scalar(&token, 20)? != 0,
    })
}
fn parse_user_sid(b: &[u8]) -> io::Result<String> {
    if b.len() < 8 || b[0] != 1 || b[1] > 15 {
        return Err(invalid());
    }
    let n = 8 + usize::from(b[1]) * 4;
    let body = b.get(8..n).ok_or_else(invalid)?;
    let auth = b[2..8].iter().fold(0u64, |a, &x| (a << 8) | u64::from(x));
    let authority = if auth > u32::MAX as u64 {
        format!("0x{auth:012x}")
    } else {
        auth.to_string()
    };
    let mut text = format!("S-1-{authority}");
    for word in body.as_chunks::<4>().0 {
        text.push_str(&format!("-{}", u32::from_le_bytes(*word)));
    }
    Ok(text)
}
#[cfg(test)]
mod identity_tests {
    use super::*;
    #[test]
    fn sid_bounds() {
        let b = [1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0];
        assert_eq!(parse_user_sid(&b).unwrap(), "S-1-5-18");
        for n in 0..b.len() {
            assert!(parse_user_sid(&b[..n]).is_err());
        }
    }
    #[test]
    fn current_identity_is_stable() {
        let a = current_identity().unwrap();
        let b = current_identity().unwrap();
        assert_eq!(a, b);
        assert!(a.sid.starts_with("S-1-"));
        assert!(!a.profile_path.is_empty());
    }
}
