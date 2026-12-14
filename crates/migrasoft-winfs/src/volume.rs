//! Read-only volume identity from an already opened local directory handle.
//! A GUID path is an observation, not permission to open a shadow device.
use std::io;
const PREFIX: &str = r"\\?\Volume{";
fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid volume GUID path")
}

/// Split a Win32 GUID-form final path into the volume root and relative path.
/// Only the shape is validated; callers must separately validate path components.
pub fn split_guid_path(path: &str) -> io::Result<(String, String)> {
    let tail = path.strip_prefix(PREFIX).ok_or_else(invalid)?;
    let (guid, relative) = tail.split_once("}\\").ok_or_else(invalid)?;
    if guid.len() != 36
        || !guid.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
        || relative.contains('\0')
        || relative.starts_with('\\')
    {
        return Err(invalid());
    }
    Ok((
        format!("{PREFIX}{}}}\\", guid.to_ascii_lowercase()),
        relative.to_owned(),
    ))
}

#[cfg(windows)]
mod native {
    use super::*;
    use std::{ffi::c_void, fs::File, os::windows::io::AsRawHandle, ptr};
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFinalPathNameByHandleW(
            file: *mut c_void,
            path: *mut u16,
            length: u32,
            flags: u32,
        ) -> u32;
        fn GetVolumeInformationByHandleW(
            file: *mut c_void,
            name: *mut u16,
            name_len: u32,
            serial: *mut u32,
            max_component: *mut u32,
            flags: *mut u32,
            fs: *mut u16,
            fs_len: u32,
        ) -> i32;
        fn GetDriveTypeW(root: *const u16) -> u32;
    }
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct VolumeLocation {
        pub guid_root: String,
        pub relative: String,
        pub filesystem: String,
        pub serial: u32,
        pub drive_type: u32,
        pub file_compression_supported: bool,
        pub sparse_files_supported: bool,
    }
    pub fn directory_volume(file: &File) -> io::Result<VolumeLocation> {
        if !file.metadata()?.is_dir() {
            return Err(invalid());
        }
        entry_volume(file)
    }

    #[cfg(feature = "vss-production")]
    pub fn verify_shadow_directory(
        file: &File,
        device: u32,
        relative: &str,
        serial: u32,
        index: u64,
    ) -> io::Result<()> {
        let (identity, _) = crate::inspect(file)?;
        if !file.metadata()?.is_dir()
            || identity.volume_serial != serial
            || identity.file_index != index
        {
            return Err(invalid());
        }
        let mut path = vec![0u16; 32768];
        // SAFETY: live directory handle and a fixed writable UTF-16 buffer. VOLUME_NAME_NT.
        let count = unsafe {
            GetFinalPathNameByHandleW(
                file.as_raw_handle(),
                path.as_mut_ptr(),
                path.len() as u32,
                2,
            )
        } as usize;
        if count == 0 || count >= path.len() || path[count] != 0 {
            return Err(invalid());
        }
        let path = String::from_utf16(&path[..count]).map_err(|_| invalid())?;
        let expected = format!(r"\Device\HarddiskVolumeShadowCopy{device}\{relative}");
        if !path.eq_ignore_ascii_case(&expected) {
            return Err(invalid());
        }
        Ok(())
    }

    pub fn entry_volume(file: &File) -> io::Result<VolumeLocation> {
        // VOLUME_NAME_GUID | FILE_NAME_NORMALIZED. Fixed bounded buffer; no truncation.
        let mut path = vec![0u16; 32768];
        let n = unsafe {
            GetFinalPathNameByHandleW(
                file.as_raw_handle(),
                path.as_mut_ptr(),
                path.len() as u32,
                1,
            )
        } as usize;
        if n == 0 {
            return Err(io::Error::last_os_error());
        }
        if n >= path.len() || path[n] != 0 {
            return Err(invalid());
        }
        let text = String::from_utf16(&path[..n]).map_err(|_| invalid())?;
        let (guid_root, relative) = split_guid_path(&text)?;
        let mut fs = [0u16; 64];
        let mut serial = 0;
        let mut flags = 0;
        let ok = unsafe {
            GetVolumeInformationByHandleW(
                file.as_raw_handle(),
                ptr::null_mut(),
                0,
                &mut serial,
                ptr::null_mut(),
                &mut flags,
                fs.as_mut_ptr(),
                fs.len() as u32,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let end = fs.iter().position(|n| *n == 0).ok_or_else(invalid)?;
        if end == 0 {
            return Err(invalid());
        }
        let filesystem = String::from_utf16(&fs[..end]).map_err(|_| invalid())?;
        let root: Vec<u16> = guid_root.encode_utf16().chain([0]).collect();
        let drive_type = unsafe { GetDriveTypeW(root.as_ptr()) };
        Ok(VolumeLocation {
            guid_root,
            relative,
            filesystem,
            serial,
            drive_type,
            file_compression_supported: flags & 0x10 != 0,
            sparse_files_supported: flags & 0x40 != 0,
        })
    }
}
#[cfg(all(windows, feature = "vss-production"))]
pub use native::verify_shadow_directory;
#[cfg(windows)]
pub use native::{VolumeLocation, directory_volume, entry_volume};

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalized_volume_and_relative() {
        let (root, relative) =
            split_guid_path(r"\\?\Volume{ABCDEF12-1234-1234-1234-123456789ABC}\Users\A").unwrap();
        assert_eq!(root, r"\\?\Volume{abcdef12-1234-1234-1234-123456789abc}\");
        assert_eq!(relative, r"Users\A");
        assert_eq!(split_guid_path(&root).unwrap().1, "");
    }
    #[test]
    fn rejects_device_unc_invalid_guid_and_ambiguous_separator() {
        for path in [
            r"C:\Users\A",
            r"\\?\UNC\server\share",
            r"\\?\GLOBALROOT\Device\HarddiskVolumeShadowCopy1",
            r"\\?\Volume{garbage}\A",
            r"\\?\Volume{abcdef12-1234-1234-1234-123456789abc}\\A",
        ] {
            assert!(split_guid_path(path).is_err(), "{path}");
        }
    }
}
