//! Read-only MSI property inspection, no install/custom-action execution.
use std::{io, os::windows::ffi::OsStrExt, path::Path};
#[link(name = "msi")]
unsafe extern "system" {
    fn MsiOpenDatabaseW(path: *const u16, persist: *const u16, db: *mut u32) -> u32;
    fn MsiDatabaseOpenViewW(db: u32, query: *const u16, view: *mut u32) -> u32;
    fn MsiViewExecute(view: u32, record: u32) -> u32;
    fn MsiViewFetch(view: u32, record: *mut u32) -> u32;
    fn MsiRecordGetStringW(record: u32, field: u32, value: *mut u16, len: *mut u32) -> u32;
    fn MsiCloseHandle(handle: u32) -> u32;
}
struct Handle(u32);
impl Drop for Handle {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                MsiCloseHandle(self.0);
            }
        }
    }
}
fn result(code: u32) -> io::Result<()> {
    if code == 0 {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "MSI metadata read failed ({code})"
        )))
    }
}
fn text(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
fn property(db: &Handle, key: &str) -> io::Result<String> {
    // The only callers pass four compile-time property names, never catalog input.
    let sql = text(&format!(
        "SELECT `Value` FROM `Property` WHERE `Property` = '{key}'"
    ));
    let mut view = Handle(0);
    let mut record = Handle(0);
    // SAFETY: valid MSI handles and NUL-terminated UTF-16; output buffers sized below.
    unsafe {
        result(MsiDatabaseOpenViewW(db.0, sql.as_ptr(), &mut view.0))?;
        result(MsiViewExecute(view.0, 0))?;
        result(MsiViewFetch(view.0, &mut record.0))?;
    }
    let mut value = [0u16; 2049];
    let mut len = value.len() as u32;
    unsafe {
        result(MsiRecordGetStringW(
            record.0,
            1,
            value.as_mut_ptr(),
            &mut len,
        ))?;
    }
    if len == 0 || len as usize >= value.len() {
        return Err(io::Error::other("invalid MSI property length"));
    }
    String::from_utf16(&value[..len as usize])
        .map_err(|_| io::Error::other("invalid MSI property encoding"))
}
#[derive(Debug)]
pub struct MsiIdentity {
    pub code: String,
    pub version: String,
    pub name: String,
    pub manufacturer: String,
}
pub fn inspect_msi(path: &Path) -> io::Result<MsiIdentity> {
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    if wide.contains(&0) || wide.len() > 32766 {
        return Err(io::Error::other("invalid MSI path"));
    }
    wide.push(0);
    let mut db = Handle(0);
    // SAFETY: valid path and out pointer; NULL persistence is MSIDBOPEN_READONLY.
    unsafe {
        result(MsiOpenDatabaseW(wide.as_ptr(), std::ptr::null(), &mut db.0))?;
    }
    Ok(MsiIdentity {
        code: property(&db, "ProductCode")?,
        version: property(&db, "ProductVersion")?,
        name: property(&db, "ProductName")?,
        manufacturer: property(&db, "Manufacturer")?,
    })
}

#[link(name = "msi")]
unsafe extern "system" {
    fn MsiQueryProductStateW(product: *const u16) -> i32;
    fn MsiGetProductInfoW(
        product: *const u16,
        property: *const u16,
        value: *mut u16,
        len: *mut u32,
    ) -> u32;
}
/// Query current-user/machine visibility using Windows Installer, not registry text.
pub fn product_state(code: &str) -> i32 {
    let code = text(code);
    unsafe { MsiQueryProductStateW(code.as_ptr()) }
}
pub fn installed_version(code: &str) -> io::Result<String> {
    let code = text(code);
    let prop = text("VersionString");
    let mut buf = [0u16; 256];
    let mut n = buf.len() as u32;
    unsafe {
        result(MsiGetProductInfoW(
            code.as_ptr(),
            prop.as_ptr(),
            buf.as_mut_ptr(),
            &mut n,
        ))?;
    }
    if n == 0 || n as usize >= buf.len() {
        return Err(io::Error::other("invalid installed MSI version"));
    }
    String::from_utf16(&buf[..n as usize])
        .map_err(|_| io::Error::other("invalid installed MSI version encoding"))
}
/// Conservative media check: only embedded cabinets are accepted. This does not
/// certify custom actions or prove an installer has no network dependencies.
pub fn embedded_media_only(path: &Path) -> io::Result<()> {
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    if wide.contains(&0) || wide.len() > 32766 {
        return Err(io::Error::other("invalid MSI path"));
    }
    wide.push(0);
    let mut db = Handle(0);
    let mut view = Handle(0);
    let query = text("SELECT `Cabinet` FROM `Media`");
    unsafe {
        result(MsiOpenDatabaseW(wide.as_ptr(), std::ptr::null(), &mut db.0))?;
        result(MsiDatabaseOpenViewW(db.0, query.as_ptr(), &mut view.0))?;
        result(MsiViewExecute(view.0, 0))?;
    }
    let mut count = 0;
    loop {
        let mut rec = Handle(0);
        let rc = unsafe { MsiViewFetch(view.0, &mut rec.0) };
        if rc == 259 {
            break;
        }
        result(rc)?;
        count += 1;
        if count > 1024 {
            return Err(io::Error::other("MSI media limit"));
        }
        let mut buf = [0u16; 256];
        let mut len = buf.len() as u32;
        unsafe {
            result(MsiRecordGetStringW(rec.0, 1, buf.as_mut_ptr(), &mut len))?;
        }
        if len < 2 || len as usize >= buf.len() || buf[0] != u16::from(b'#') {
            return Err(io::Error::other(
                "MSI requires external or unspecified media",
            ));
        }
    }
    if count == 0 {
        return Err(io::Error::other("MSI media not established"));
    }
    Ok(())
}
