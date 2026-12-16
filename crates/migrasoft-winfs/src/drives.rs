//! The drives a backup can be written to or read from.

/// A drive with a letter that is ready to use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drive {
    /// The drive's root folder, such as `E:\`.
    pub root: String,
    /// The name the user gave the drive, or an empty string.
    pub label: String,
    /// True for a USB stick, memory card or other removable drive.
    pub removable: bool,
    /// Bytes the signed-in user can still write.
    pub free: u64,
    pub total: u64,
}

#[cfg(windows)]
mod native {
    use super::Drive;
    use std::ptr;

    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    /// Longest volume label Windows allows, plus the terminating null.
    const LABEL_LEN: usize = 262;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLogicalDrives() -> u32;
        fn GetDriveTypeW(root: *const u16) -> u32;
        fn GetDiskFreeSpaceExW(
            root: *const u16,
            free_to_caller: *mut u64,
            total: *mut u64,
            total_free: *mut u64,
        ) -> i32;
        fn GetVolumeInformationW(
            root: *const u16,
            label: *mut u16,
            label_len: u32,
            serial: *mut u32,
            component_len: *mut u32,
            flags: *mut u32,
            file_system: *mut u16,
            file_system_len: u32,
        ) -> i32;
        fn SetThreadErrorMode(mode: u32, old: *mut u32) -> i32;
        fn GetVolumePathNameW(path: *const u16, root: *mut u16, root_len: u32) -> i32;
    }

    /// Do not show a "no disk in drive" box for an empty card reader.
    const SEM_FAILCRITICALERRORS: u32 = 1;

    pub fn list() -> Vec<Drive> {
        let mut previous_mode = 0;
        // SAFETY: changes the error mode of this thread only, and puts it back below.
        unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, &mut previous_mode) };
        // SAFETY: takes no arguments and returns a bit per drive letter.
        let letters = unsafe { GetLogicalDrives() };
        let drives = (0..26u8)
            .filter(|bit| letters & (1 << bit) != 0)
            .filter_map(|bit| drive(char::from(b'A' + bit)))
            .collect();
        // SAFETY: restores the mode saved above.
        unsafe { SetThreadErrorMode(previous_mode, ptr::null_mut()) };
        drives
    }

    pub fn free_space(folder: &std::path::Path) -> std::io::Result<u64> {
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = folder.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut free = 0u64;
        // SAFETY: `wide` is a null-terminated path that outlives the call, and the
        // output pointers are a live local or null, which the call allows.
        let found = unsafe {
            GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, ptr::null_mut(), ptr::null_mut())
        };
        if found == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(free)
    }

    pub fn file_system(folder: &std::path::Path) -> std::io::Result<String> {
        use std::os::windows::ffi::OsStrExt;
        // The longest path Windows takes, for the root of the volume that holds it.
        const PATH_LEN: usize = 32_768;
        const NAME_LEN: usize = 261;
        let wide: Vec<u16> = folder.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut root = vec![0u16; PATH_LEN];
        let mut name = [0u16; NAME_LEN];
        // SAFETY: `wide` is a null-terminated path that outlives both calls; `root`
        // and `name` are writable for the lengths given, and the second call reads
        // `root`, which the first filled with a null-terminated path.
        let found = unsafe {
            GetVolumePathNameW(wide.as_ptr(), root.as_mut_ptr(), PATH_LEN as u32) != 0
                && GetVolumeInformationW(
                    root.as_ptr(),
                    ptr::null_mut(),
                    0,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    name.as_mut_ptr(),
                    NAME_LEN as u32,
                ) != 0
        };
        if !found {
            return Err(std::io::Error::last_os_error());
        }
        let length = name.iter().position(|&c| c == 0).unwrap_or(0);
        Ok(String::from_utf16_lossy(&name[..length]))
    }

    fn drive(letter: char) -> Option<Drive> {
        let root = format!("{letter}:\\");
        let wide: Vec<u16> = root.encode_utf16().chain(Some(0)).collect();
        // SAFETY: `wide` is a null-terminated root path that outlives each call, and
        // every output pointer refers to a live local of the size the call expects.
        unsafe {
            let kind = GetDriveTypeW(wide.as_ptr());
            if kind != DRIVE_REMOVABLE && kind != DRIVE_FIXED {
                return None;
            }
            let (mut free, mut total) = (0u64, 0u64);
            if GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, ptr::null_mut()) == 0 {
                // No disk in the drive, or it cannot be read.
                return None;
            }
            let mut label = [0u16; LABEL_LEN];
            let named = GetVolumeInformationW(
                wide.as_ptr(),
                label.as_mut_ptr(),
                LABEL_LEN as u32,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                0,
            ) != 0;
            let length = label.iter().position(|&c| c == 0).unwrap_or(0);
            Some(Drive {
                root,
                label: if named {
                    String::from_utf16_lossy(&label[..length])
                } else {
                    String::new()
                },
                removable: kind == DRIVE_REMOVABLE,
                free,
                total,
            })
        }
    }
}

/// Bytes the signed-in user can still write to the drive that holds `folder`.
#[cfg(windows)]
pub fn free_space(folder: &std::path::Path) -> std::io::Result<u64> {
    native::free_space(folder)
}

/// The file system of the drive that holds `folder`, as Windows names it:
/// "NTFS", "exFAT", "FAT32", "FAT", "ReFS" and so on.
#[cfg(windows)]
pub fn file_system(folder: &std::path::Path) -> std::io::Result<String> {
    native::file_system(folder)
}

/// The removable and fixed drives that are ready, in letter order. Network
/// drives, optical drives and empty card readers are left out.
#[cfg(windows)]
pub fn list() -> Vec<Drive> {
    native::list()
}

#[cfg(not(windows))]
pub fn list() -> Vec<Drive> {
    Vec::new()
}

#[cfg(all(test, windows))]
mod tests {
    use super::{file_system, free_space, list};

    #[test]
    fn free_space_is_reported_for_a_folder_and_not_for_a_missing_one() {
        let folder = std::env::temp_dir();
        let free = free_space(&folder).unwrap();
        let drive = list().into_iter().find(|d| {
            folder
                .to_string_lossy()
                .to_uppercase()
                .starts_with(&d.root.to_uppercase())
        });
        // Other programs write to the drive meanwhile, so the two readings only agree roughly.
        if let Some(drive) = drive {
            assert!(free.abs_diff(drive.free) < 1024 * 1024 * 1024);
        }
        assert!(free_space(std::path::Path::new("Q:\\no such folder here")).is_err());
    }

    #[test]
    fn the_file_system_is_named_for_a_folder_and_not_for_a_missing_drive() {
        // Windows itself is installed on NTFS.
        let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        assert_eq!(file_system(std::path::Path::new(&system)).unwrap(), "NTFS");
        // The folder need not exist: the drive it would be on is asked.
        let temp = std::env::temp_dir().join("no such folder here");
        assert!(!file_system(&temp).unwrap().is_empty());
        assert!(
            file_system(std::path::Path::new(
                r"\\?\Volume{00000000-0000-0000-0000-000000000000}\"
            ))
            .is_err()
        );
    }

    #[test]
    fn the_system_drive_is_listed_as_a_fixed_drive_with_room_reported() {
        let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        let drives = list();
        let found = drives
            .iter()
            .find(|d| d.root.eq_ignore_ascii_case(&format!("{system}\\")))
            .unwrap_or_else(|| panic!("{system} not in {drives:?}"));
        assert!(!found.removable);
        assert!(found.total > 0 && found.free <= found.total);
        let roots: Vec<_> = drives.iter().map(|d| &d.root).collect();
        let mut sorted = roots.clone();
        sorted.sort();
        assert_eq!(roots, sorted);
    }
}
