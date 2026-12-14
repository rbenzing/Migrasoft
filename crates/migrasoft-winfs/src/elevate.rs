//! Restarting the app with administrator rights.
//!
//! Backing up another user's profile needs administrator rights. The app does
//! not hold them from the start: when they are needed it starts a second copy
//! of itself through the Windows consent prompt and the first copy closes. No
//! password or other secret is handed from one copy to the other; only the
//! arguments given here, which the new copy must treat as untrusted input.

/// The argument a copy started with administrator rights is given, followed by
/// the process number of the copy that started it and is now closing.
pub const AFTER_ARGUMENT: &str = "--after";

/// Joins arguments into one command line that Windows splits back into the same
/// arguments (the rules of `CommandLineToArgvW`).
pub fn command_line(arguments: &[String]) -> String {
    let mut line = String::new();
    for argument in arguments {
        if !line.is_empty() {
            line.push(' ');
        }
        let plain = !argument.is_empty()
            && !argument
                .chars()
                .any(|c| matches!(c, ' ' | '\t' | '\n' | '\x0b' | '"'));
        if plain {
            line.push_str(argument);
            continue;
        }
        line.push('"');
        let mut backslashes = 0;
        for c in argument.chars() {
            match c {
                '\\' => backslashes += 1,
                '"' => {
                    // Backslashes before a quote are doubled, and the quote is escaped.
                    line.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                    backslashes = 0;
                }
                _ => {
                    line.extend(std::iter::repeat_n('\\', backslashes));
                    backslashes = 0;
                }
            }
            if c != '\\' {
                line.push(c);
            }
        }
        // Backslashes before the closing quote are doubled.
        line.extend(std::iter::repeat_n('\\', backslashes * 2));
        line.push('"');
    }
    line
}

/// What happened when the app asked for administrator rights.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restart {
    /// An elevated copy of the app is starting. This copy should close.
    Started,
    /// The user answered No at the consent prompt. Nothing changed.
    Declined,
}

#[cfg(windows)]
mod native {
    use super::{Restart, command_line};
    use std::{ffi::c_void, io, os::windows::ffi::OsStrExt, ptr, time::Duration};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, process: u32) -> *mut c_void;
        fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    /// The right to wait for a process to end, and nothing else.
    const SYNCHRONIZE: u32 = 0x0010_0000;

    pub fn wait_for_exit(process: u32, limit: Duration) {
        // SAFETY: the handle comes from OpenProcess, is checked, and is closed
        // before returning.
        unsafe {
            let handle = OpenProcess(SYNCHRONIZE, 0, process);
            // No such process any more: nothing to wait for.
            if handle.is_null() {
                return;
            }
            WaitForSingleObject(handle, u32::try_from(limit.as_millis()).unwrap_or(u32::MAX));
            CloseHandle(handle);
        }
    }

    /// `SHELLEXECUTEINFOW`.
    #[repr(C)]
    struct ShellExecuteInfo {
        size: u32,
        mask: u32,
        window: *mut c_void,
        verb: *const u16,
        file: *const u16,
        parameters: *const u16,
        directory: *const u16,
        show: i32,
        instance: *mut c_void,
        id_list: *mut c_void,
        class: *const u16,
        class_key: *mut c_void,
        hot_key: u32,
        icon_or_monitor: *mut c_void,
        process: *mut c_void,
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteExW(info: *mut ShellExecuteInfo) -> i32;
    }

    /// Wait for the launch to finish before returning, so a failure is reported here.
    const SEE_MASK_NOASYNC: u32 = 0x100;
    const SW_SHOWNORMAL: i32 = 1;
    const ERROR_CANCELLED: i32 = 1223;

    fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
        text.as_ref().encode_wide().chain(Some(0)).collect()
    }

    pub fn restart_elevated(arguments: &[String]) -> io::Result<Restart> {
        let executable = std::env::current_exe()?;
        let file = wide(executable.as_os_str());
        let verb = wide("runas");
        let parameters = wide(command_line(arguments));
        let mut info = ShellExecuteInfo {
            size: size_of::<ShellExecuteInfo>() as u32,
            mask: SEE_MASK_NOASYNC,
            window: ptr::null_mut(),
            verb: verb.as_ptr(),
            file: file.as_ptr(),
            parameters: parameters.as_ptr(),
            directory: ptr::null(),
            show: SW_SHOWNORMAL,
            instance: ptr::null_mut(),
            id_list: ptr::null_mut(),
            class: ptr::null(),
            class_key: ptr::null_mut(),
            hot_key: 0,
            icon_or_monitor: ptr::null_mut(),
            process: ptr::null_mut(),
        };
        // SAFETY: `info` is fully initialized, its size field is set, and every
        // pointer in it refers to a null-terminated buffer that outlives the call.
        if unsafe { ShellExecuteExW(&mut info) } != 0 {
            return Ok(Restart::Started);
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(ERROR_CANCELLED) {
            return Ok(Restart::Declined);
        }
        Err(error)
    }
}

/// Starts a copy of this app with administrator rights, passing it `arguments`.
/// Windows shows its consent prompt first.
#[cfg(windows)]
pub fn restart_elevated(arguments: &[String]) -> std::io::Result<Restart> {
    native::restart_elevated(arguments)
}

/// Waits until the process with this number has ended, or `limit` has passed.
/// Returns at once if there is no such process.
#[cfg(windows)]
pub fn wait_for_exit(process: u32, limit: std::time::Duration) {
    native::wait_for_exit(process, limit);
}

#[cfg(test)]
mod tests {
    use super::command_line;

    fn line(arguments: &[&str]) -> String {
        command_line(
            &arguments
                .iter()
                .map(|a| (*a).to_owned())
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn plain_arguments_are_joined_with_spaces() {
        assert_eq!(line(&["--resume", "abc123"]), "--resume abc123");
        assert_eq!(line(&[]), "");
    }

    #[test]
    fn arguments_with_spaces_or_nothing_in_them_are_quoted() {
        assert_eq!(line(&["C:\\Users\\Ann Lee"]), "\"C:\\Users\\Ann Lee\"");
        assert_eq!(line(&["", "x"]), "\"\" x");
        assert_eq!(line(&["a\tb"]), "\"a\tb\"");
    }

    #[test]
    fn quotes_and_trailing_backslashes_cannot_end_an_argument_early() {
        // The cases from Microsoft's description of CommandLineToArgvW.
        assert_eq!(line(&["say \"hi\""]), "\"say \\\"hi\\\"\"");
        assert_eq!(line(&["C:\\My Folder\\"]), "\"C:\\My Folder\\\\\"");
        assert_eq!(line(&["a\\\\\"b"]), "\"a\\\\\\\\\\\"b\"");
        assert_eq!(line(&["x\" --other"]), "\"x\\\" --other\"");
        // Backslashes that are not before a quote stay as they are.
        assert_eq!(line(&["a\\b c"]), "\"a\\b c\"");
    }

    #[cfg(windows)]
    #[test]
    fn windows_splits_the_line_back_into_the_same_arguments() {
        use std::{ffi::c_void, os::windows::ffi::OsStrExt};
        #[link(name = "shell32")]
        unsafe extern "system" {
            fn CommandLineToArgvW(line: *const u16, count: *mut i32) -> *mut *mut u16;
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn LocalFree(memory: *mut c_void) -> *mut c_void;
        }
        let arguments = [
            "--resume",
            "",
            "C:\\Users\\Ann Lee\\",
            "say \"hi\"",
            "a\\\\\"b",
            "x\" --other",
            "tab\there",
            "plain\\path\\",
        ];
        // The first item of a command line is the program name, parsed by other rules.
        let full = format!("app.exe {}", line(&arguments));
        let wide: Vec<u16> = std::ffi::OsStr::new(&full)
            .encode_wide()
            .chain(Some(0))
            .collect();
        let mut count = 0;
        // SAFETY: `wide` is null-terminated; the returned block is read within
        // `count` items, each null-terminated, and freed once.
        let parsed = unsafe {
            let items = CommandLineToArgvW(wide.as_ptr(), &mut count);
            assert!(!items.is_null());
            let mut parsed = Vec::new();
            for index in 0..count as usize {
                let item = *items.add(index);
                let length = (0..).take_while(|&i| *item.add(i) != 0).count();
                parsed.push(String::from_utf16(std::slice::from_raw_parts(item, length)).unwrap());
            }
            LocalFree(items.cast());
            parsed
        };
        assert_eq!(parsed[1..], arguments);
    }
}

#[cfg(all(test, windows))]
mod wait_tests {
    use super::wait_for_exit;
    use std::{
        process::Command,
        time::{Duration, Instant},
    };

    #[test]
    fn waiting_ends_when_the_process_does_and_at_once_if_there_is_none() {
        // About two seconds of doing nothing.
        let mut child = Command::new("ping")
            .args(["-n", "3", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let started = Instant::now();
        wait_for_exit(child.id(), Duration::from_secs(30));
        let waited = started.elapsed();
        assert!(child.try_wait().unwrap().is_some(), "it had ended");
        assert!(waited > Duration::from_millis(500) && waited < Duration::from_secs(20));

        // The limit is kept when the process outlives it.
        let mut slow = Command::new("ping")
            .args(["-n", "6", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let started = Instant::now();
        wait_for_exit(slow.id(), Duration::from_millis(300));
        assert!(started.elapsed() < Duration::from_secs(2));
        slow.kill().unwrap();
        slow.wait().unwrap();

        // A process number that is not in use: nothing to wait for.
        let started = Instant::now();
        wait_for_exit(child.id(), Duration::from_secs(30));
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
