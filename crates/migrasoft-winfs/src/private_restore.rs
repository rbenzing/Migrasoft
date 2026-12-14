//! Narrow creation-only security boundary. No ACL changes to existing objects.
//! All security principals come from the current token or a fixed SID allowlist.
use std::{
    ffi::c_void,
    fs::File,
    io,
    os::windows::{ffi::OsStrExt, io::FromRawHandle},
    path::Path,
    ptr,
};
#[repr(C)]
struct SecurityAttributes {
    length: u32,
    descriptor: *mut c_void,
    inherit: i32,
}
#[link(name = "advapi32")]
unsafe extern "system" {
    fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
        text: *const u16,
        revision: u32,
        descriptor: *mut *mut c_void,
        size: *mut u32,
    ) -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LocalFree(memory: *mut c_void) -> *mut c_void;
    fn CreateDirectoryW(path: *const u16, attributes: *const SecurityAttributes) -> i32;
    fn CreateFileW(
        path: *const u16,
        access: u32,
        share: u32,
        attributes: *mut c_void,
        creation: u32,
        flags: u32,
        template: *mut c_void,
    ) -> *mut c_void;
}
struct Descriptor(*mut c_void);
impl Drop for Descriptor {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                LocalFree(self.0);
            }
        }
    }
}
fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "unsupported private recovery security parameters",
    )
}
fn safe_sid(s: &str) -> bool {
    let Some(tail) = s.strip_prefix("S-1-") else {
        return false;
    };
    let p: Vec<_> = tail.split('-').collect();
    (2..=16).contains(&p.len())
        && p.iter().all(|v| {
            !v.is_empty()
                && v.len() <= 10
                && v.bytes().all(|b| b.is_ascii_digit())
                && (v.len() == 1 || !v.starts_with('0'))
                && v.parse::<u32>().is_ok()
        })
}
fn wide_path(p: &Path) -> io::Result<Vec<u16>> {
    let text = p.to_str().ok_or_else(invalid)?;
    // Canonical local paths may carry the verbatim drive prefix. Do not allow
    // device namespaces, network paths, named streams or ambiguous components.
    let ordinary = text.strip_prefix(r"\\?\").unwrap_or(text);
    if !crate::local_drive(ordinary)
        || ordinary.len() < 4
        || ordinary[3..].split('\\').any(|part| {
            if part.is_empty()
                || part.ends_with([' ', '.'])
                || part
                    .chars()
                    .any(|c| c.is_control() || "/:*?\"<>|".contains(c))
            {
                return true;
            }
            let base = part
                .split('.')
                .next()
                .unwrap_or("")
                .trim_end_matches(' ')
                .to_ascii_uppercase();
            matches!(
                base.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            ) || ["COM", "LPT"].iter().any(|prefix| {
                base.strip_prefix(*prefix).is_some_and(|n| {
                    matches!(
                        n,
                        "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                    )
                })
            })
        })
    {
        return Err(invalid());
    }
    let mut wide: Vec<_> = p.as_os_str().encode_wide().collect();
    if !p.is_absolute() || wide.is_empty() || wide.len() > 32766 || wide.contains(&0) {
        return Err(invalid());
    }
    wide.push(0);
    Ok(wide)
}
fn descriptor(sddl: &str) -> io::Result<Descriptor> {
    let wide: Vec<_> = sddl.encode_utf16().chain([0]).collect();
    let mut result = Descriptor(ptr::null_mut());
    // SAFETY: NUL-terminated locally constructed SDDL; output released with LocalFree.
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            wide.as_ptr(),
            1,
            &mut result.0,
            ptr::null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    if result.0.is_null() {
        return Err(invalid());
    }
    Ok(result)
}
fn token(expected_user: &str, expected_group: &str) -> io::Result<()> {
    let user = crate::current_identity()?;
    let group = crate::current_primary_group()?;
    if user.elevated
        || user.sid != expected_user
        || group != expected_group
        || !safe_sid(expected_user)
        || !safe_sid(expected_group)
    {
        return Err(invalid());
    }
    Ok(())
}
fn attrs(d: &Descriptor) -> SecurityAttributes {
    SecurityAttributes {
        length: std::mem::size_of::<SecurityAttributes>() as u32,
        descriptor: d.0,
        inherit: 0,
    }
}
// Creation-only, ordered explicit allow ACEs. No generic rights, arbitrary
// trustee, raw descriptor, SDDL from callers, deny or inherited ACE accepted.
fn recovery_descriptor(
    user: &str,
    group: &str,
    entries: &[(String, u8, u32)],
    directory: bool,
) -> io::Result<Descriptor> {
    token(user, group)?;
    if entries.is_empty() || entries.len() > 3 {
        return Err(invalid());
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut owner_full = false;
    let mut sddl = format!("O:{user}G:{group}D:P");
    for (sid, flags, mask) in entries {
        if !(sid == user || sid == "S-1-5-18" || sid == "S-1-5-32-544") || !seen.insert(sid) {
            return Err(invalid());
        }
        if !matches!(*mask, 0x001f01ff | 0x00120089 | 0x001200a9 | 0x001301bf)
            || (!directory && *flags != 0)
            || (directory && !matches!(*flags, 0 | 3))
        {
            return Err(invalid());
        }
        if sid == user {
            if *mask != 0x001f01ff || *flags != (if directory { 3 } else { 0 }) {
                return Err(invalid());
            }
            owner_full = true;
        }
        let inheritance = if *flags == 3 { "OICI" } else { "" };
        sddl.push_str(&format!("(A;{inheritance};0x{mask:08x};;;{sid})"));
    }
    if !owner_full {
        return Err(invalid());
    }
    descriptor(&sddl)
}
pub fn create_protected_recovery_directory(
    path: &Path,
    user: &str,
    group: &str,
    entries: &[(String, u8, u32)],
) -> io::Result<()> {
    let path = wide_path(path)?;
    let d = recovery_descriptor(user, group, entries, true)?;
    // SAFETY: locally constructed descriptor; never replaces an existing object.
    if unsafe { CreateDirectoryW(path.as_ptr(), &attrs(&d)) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
pub fn create_protected_recovery_file(
    path: &Path,
    user: &str,
    group: &str,
    entries: &[(String, u8, u32)],
) -> io::Result<File> {
    let path = wide_path(path)?;
    let d = recovery_descriptor(user, group, entries, false)?;
    // SAFETY: CREATE_NEW, no sharing, noninherited handle, owned descriptor.
    let mut attributes = attrs(&d);
    let h = unsafe {
        CreateFileW(
            path.as_ptr(),
            0xc0020000,
            0,
            ptr::from_mut(&mut attributes).cast(),
            1,
            0x00200080,
            ptr::null_mut(),
        )
    };
    if h == (-1isize as *mut c_void) {
        return Err(io::Error::last_os_error());
    }
    if h.is_null() {
        return Err(invalid());
    }
    Ok(unsafe { File::from_raw_handle(h) })
}
pub fn create_private_recovery_directory(path: &Path, user: &str, group: &str) -> io::Result<()> {
    create_protected_recovery_directory(
        path,
        user,
        group,
        &[
            (user.into(), 3, 0x001f01ff),
            ("S-1-5-18".into(), 3, 0x001f01ff),
        ],
    )
}
pub fn create_private_recovery_file(
    path: &Path,
    user: &str,
    group: &str,
    trustees: &[String],
) -> io::Result<File> {
    let entries: Vec<_> = trustees
        .iter()
        .map(|sid| (sid.clone(), 0, 0x001f01ff))
        .collect();
    create_protected_recovery_file(path, user, group, &entries)
}
