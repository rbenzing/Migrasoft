use std::{ffi::OsString, io, os::windows::ffi::OsStringExt, path::PathBuf};
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemDirectoryW(path: *mut u16, size: u32) -> u32;
}
fn system_executable(name: &str) -> io::Result<PathBuf> {
    let mut buf = [0u16; 32768];
    let n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return Err(io::Error::other("Windows system directory unavailable"));
    }
    let p = PathBuf::from(OsString::from_wide(&buf[..n])).join(name);
    if !p.is_absolute() || !p.is_file() {
        return Err(io::Error::other("Windows system executable unavailable"));
    }
    Ok(p)
}
pub fn wsl_executable() -> io::Result<PathBuf> {
    system_executable("wsl.exe")
}
pub fn msiexec_executable() -> io::Result<PathBuf> {
    system_executable("msiexec.exe")
}
/// Resolve the inbox Windows PowerShell host, never via PATH.
pub fn powershell_executable() -> io::Result<PathBuf> {
    system_executable(r"WindowsPowerShell\v1.0\powershell.exe")
}
