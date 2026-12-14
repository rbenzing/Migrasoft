//! Read-only process token inspection. No impersonation, privilege adjustment or elevation.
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
    fn LookupPrivilegeValueW(system: *const u16, name: *const u16, luid: *mut Luid) -> i32;
}
#[repr(C)]
#[derive(Default, Clone, Copy, PartialEq, Eq)]
struct Luid {
    low: u32,
    high: i32,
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Privilege {
    pub name: &'static str,
    pub present: bool,
    pub enabled: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenReport {
    pub elevated: bool,
    pub elevation_type: &'static str,
    pub session_id: u32,
    pub privileges: Vec<Privilege>,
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
fn parse_privileges(b: &[u8]) -> io::Result<Vec<(Luid, u32)>> {
    let count = u32::from_le_bytes(
        b.get(..4)
            .ok_or_else(invalid)?
            .try_into()
            .map_err(|_| invalid())?,
    ) as usize;
    if count > 4096 || count.checked_mul(12).and_then(|v| v.checked_add(4)) != Some(b.len()) {
        return Err(invalid());
    }
    let mut out = Vec::with_capacity(count);
    for entry in b[4..].as_chunks::<12>().0 {
        let low = u32::from_le_bytes(entry[..4].try_into().map_err(|_| invalid())?);
        let high = i32::from_le_bytes(entry[4..8].try_into().map_err(|_| invalid())?);
        let flags = u32::from_le_bytes(entry[8..12].try_into().map_err(|_| invalid())?);
        let id = Luid { low, high };
        if out.iter().any(|(existing, _)| *existing == id) {
            return Err(invalid());
        }
        out.push((id, flags));
    }
    Ok(out)
}
pub fn inspect_current_token() -> io::Result<TokenReport> {
    let mut handle = ptr::null_mut();
    // SAFETY: current-process pseudo handle; TOKEN_QUERY only; valid output pointer.
    if unsafe { OpenProcessToken(GetCurrentProcess(), 8, &mut handle) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if handle.is_null() {
        return Err(invalid());
    }
    let t = Token(handle);
    let elevation_type = match scalar(&t, 18)? {
        1 => "default",
        2 => "full",
        3 => "limited",
        _ => return Err(invalid()),
    };
    let elevated = match scalar(&t, 20)? {
        0 => false,
        1 => true,
        _ => return Err(invalid()),
    };
    let session_id = scalar(&t, 12)?;
    let mut n = 0u32;
    // SAFETY: standard length query; no data output requested.
    let ok = unsafe { GetTokenInformation(t.0, 3, ptr::null_mut(), 0, &mut n) };
    if ok != 0
        || io::Error::last_os_error().raw_os_error() != Some(122)
        || !(4..=49156).contains(&n)
    {
        return Err(invalid());
    }
    let mut storage = vec![0u32; (n as usize).div_ceil(4)];
    let mut used = 0u32;
    // SAFETY: aligned initialized output storage, size limited to allocation.
    if unsafe { GetTokenInformation(t.0, 3, storage.as_mut_ptr().cast(), n, &mut used) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if used > n {
        return Err(invalid());
    }
    // SAFETY: byte slice within initialized storage.
    let entries = parse_privileges(unsafe {
        std::slice::from_raw_parts(storage.as_ptr().cast::<u8>(), used as usize)
    })?;
    let mut privileges = Vec::new();
    for name in [
        "SeBackupPrivilege",
        "SeRestorePrivilege",
        "SeSecurityPrivilege",
        "SeTakeOwnershipPrivilege",
    ] {
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let mut id = Luid::default();
        // SAFETY: terminated UTF-16 name, local system, writable LUID.
        if unsafe { LookupPrivilegeValueW(ptr::null(), wide.as_ptr(), &mut id) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let entry = entries.iter().find(|(key, _)| *key == id);
        privileges.push(Privilege {
            name,
            present: entry.is_some(),
            enabled: entry.is_some_and(|(_, flags)| flags & 2 != 0),
        });
    }
    Ok(TokenReport {
        elevated,
        elevation_type,
        session_id,
        privileges,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn token_query_is_read_only() {
        let a = inspect_current_token().unwrap();
        let b = inspect_current_token().unwrap();
        assert_eq!(a, b);
        assert_eq!(a.privileges.len(), 4);
        assert!(a.privileges.iter().all(|p| !p.enabled || p.present));
    }
    #[test]
    fn malformed_privileges() {
        assert!(parse_privileges(&[]).is_err());
        assert!(parse_privileges(&1u32.to_le_bytes()).is_err());
        assert!(parse_privileges(&u32::MAX.to_le_bytes()).is_err());
        let mut b = 2u32.to_le_bytes().to_vec();
        b.extend([0u8; 24]);
        assert!(parse_privileges(&b).is_err());
    }
    #[test]
    fn arbitrary_and_mutated_token_buffers_never_panic() {
        let mut rng = crate::fuzz::Rng::new(0x70c3);
        let mut privilege = 1u32.to_le_bytes().to_vec();
        privilege.extend(7u32.to_le_bytes());
        privilege.extend((-1i32).to_le_bytes());
        privilege.extend(2u32.to_le_bytes());
        let sid = [1u8, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 32, 2, 0, 0];
        let (mut privileges, mut sids) = (0, 0);
        for i in 0..40_000 {
            let input = if i % 5 == 0 {
                let n = rng.below(60);
                rng.bytes(n)
            } else {
                rng.mutate(&privilege)
            };
            if let Ok(list) = parse_privileges(&input) {
                privileges += 1;
                for (k, (id, _)) in list.iter().enumerate() {
                    assert!(
                        !list[..k].iter().any(|(other, _)| other == id),
                        "duplicate privilege accepted"
                    );
                }
            }
            let input = if i % 5 == 0 {
                let n = rng.below(40);
                rng.bytes(n)
            } else {
                rng.mutate(&sid)
            };
            if let Ok(text) = parse_user_sid(&input) {
                sids += 1;
                assert!(text.starts_with("S-1-"));
            }
        }
        assert!(
            privileges > 100 && sids > 100,
            "accepted {privileges} privilege lists and {sids} SIDs"
        );
    }
    #[test]
    fn privilege_record() {
        let mut b = 1u32.to_le_bytes().to_vec();
        b.extend(7u32.to_le_bytes());
        b.extend((-1i32).to_le_bytes());
        b.extend(2u32.to_le_bytes());
        let p = parse_privileges(&b).unwrap();
        assert_eq!(p[0].0.low, 7);
        assert_eq!(p[0].0.high, -1);
        assert_eq!(p[0].1, 2);
    }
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

/// Read the actual process token's primary group; never infer it from a username.
pub fn current_primary_group() -> io::Result<String> {
    let mut h = ptr::null_mut();
    if unsafe { OpenProcessToken(GetCurrentProcess(), 8, &mut h) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if h.is_null() {
        return Err(invalid());
    }
    let token = Token(h);
    let mut size = 0u32;
    if unsafe { GetTokenInformation(token.0, 5, ptr::null_mut(), 0, &mut size) } != 0
        || io::Error::last_os_error().raw_os_error() != Some(122)
        || !(16..=65536).contains(&size)
    {
        return Err(invalid());
    }
    let mut storage = vec![0usize; (size as usize).div_ceil(std::mem::size_of::<usize>())];
    let mut used = 0u32;
    if unsafe { GetTokenInformation(token.0, 5, storage.as_mut_ptr().cast(), size, &mut used) } == 0
    {
        return Err(io::Error::last_os_error());
    }
    if used > size || used < 16 {
        return Err(invalid());
    }
    let offset = storage[0]
        .checked_sub(storage.as_ptr() as usize)
        .ok_or_else(invalid)?;
    // SAFETY: returned byte count is bounded by initialized storage; SID parser checks length.
    let bytes = unsafe { std::slice::from_raw_parts(storage.as_ptr().cast::<u8>(), used as usize) };
    parse_user_sid(bytes.get(offset..).ok_or_else(invalid)?)
}
