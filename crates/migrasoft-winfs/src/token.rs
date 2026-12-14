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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentIdentity {
    pub sid: String,
    /// True if the app has administrator rights now.
    pub elevated: bool,
    /// True if the signed-in user is an administrator whose rights are held
    /// back until asked for: the Windows prompt then needs only a Yes, and the
    /// app stays this user's. For anyone else the prompt asks for another
    /// account's password, and the app would run as that other account.
    pub can_elevate: bool,
}
/// The account the app runs as, read from the process itself rather than from
/// the user name or the environment.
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
    /// `TokenElevationType`, and its value for an administrator without the rights in use.
    const ELEVATION_TYPE: i32 = 18;
    const LIMITED: u32 = 3;
    Ok(CurrentIdentity {
        sid: sid_text,
        elevated: scalar(&token, 20)? != 0,
        can_elevate: scalar(&token, ELEVATION_TYPE)? == LIMITED,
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
        // Rights that are in use are not rights still to be asked for.
        assert!(!(a.elevated && a.can_elevate));
    }
}
