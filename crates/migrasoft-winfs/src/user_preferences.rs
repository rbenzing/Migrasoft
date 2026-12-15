//! Typed current-user settings supported by SystemParametersInfoW, the desktop
//! picture, and telling running programs that settings have changed.
use std::{
    ffi::{OsString, c_void},
    io,
    mem::size_of,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
};

#[link(name = "user32")]
unsafe extern "system" {
    fn SystemParametersInfoW(action: u32, ui: u32, data: *mut c_void, flags: u32) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn SendMessageTimeoutW(
        window: isize,
        message: u32,
        w: usize,
        l: *const u16,
        flags: u32,
        timeout: u32,
        result: *mut usize,
    ) -> isize;
}

const UPDATE_AND_BROADCAST: u32 = 0x03; // SPIF_UPDATEINIFILE | SPIF_SENDCHANGE
const FEATURE_AVAILABLE: u32 = 0x02;

#[derive(Clone, Copy)]
enum Input {
    Scalar,
    Pointer,
    Flag { words: usize, bit: u32 },
}

#[derive(Clone, Copy)]
struct Parameter {
    get: u32,
    set: u32,
    input: Input,
}

impl Parameter {
    const fn new(get: u32, input: Input) -> Self {
        Self {
            get,
            set: get + 1,
            input,
        }
    }

    const fn flag(get: u32, words: usize, bit: u32) -> Self {
        Self::new(get, Input::Flag { words, bit })
    }

    fn get(self) -> io::Result<[u32; 6]> {
        let mut data = [0u32; 6];
        let size = match self.input {
            Input::Flag { words, .. } => (words * size_of::<u32>()) as u32,
            _ => 0,
        };
        data[0] = size;
        // SAFETY: the fixed GET operations write a scalar or a counted C struct
        // of DWORD fields. The writable stack buffer fits each supported layout.
        let success = unsafe { SystemParametersInfoW(self.get, size, data.as_mut_ptr().cast(), 0) };
        if success == 0 {
            return Err(io::Error::other(
                "Windows could not read the system setting",
            ));
        }
        if matches!(self.input, Input::Flag { .. }) && data[1] & FEATURE_AVAILABLE == 0 {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Windows reports that the accessibility feature is unavailable",
            ));
        }
        Ok(data)
    }

    fn value(self, data: &[u32; 6]) -> u32 {
        match self.input {
            Input::Flag { bit, .. } => u32::from(data[1] & bit != 0),
            _ => data[0],
        }
    }

    fn replace(self, expected: u32, new: u32) -> io::Result<()> {
        let mut data = self.get()?;
        if self.value(&data) != expected {
            return Err(io::Error::other("System setting changed before write"));
        }
        let (size, payload) = match self.input {
            Input::Scalar => (new, std::ptr::null_mut()),
            Input::Pointer => {
                data[0] = new;
                (0, data.as_mut_ptr().cast())
            }
            Input::Flag { bit, .. } => {
                if self.get == 0x003a && data[1] & 0xffff_0000 != 0 {
                    return Err(io::Error::other(
                        "Release latched or locked modifier keys and try again",
                    ));
                }
                data[1] = (data[1] & !bit) | if new == 0 { 0 } else { bit };
                (data[0], data.as_mut_ptr().cast())
            }
        };
        // SAFETY: the fixed SET calls use either uiParam with a null pointer, a
        // DWORD pointer, or a correctly sized, currently observed Win32 struct.
        let success =
            unsafe { SystemParametersInfoW(self.set, size, payload, UPDATE_AND_BROADCAST) };
        if success == 0 {
            return Err(io::Error::other(
                "Windows could not apply the system setting",
            ));
        }
        if self.value(&self.get()?) != new {
            return Err(io::Error::other("System setting readback differs"));
        }
        Ok(())
    }
}

/// The file Windows shows as the desktop picture, or nothing when the desktop
/// has a plain colour.
pub fn desktop_picture() -> io::Result<Option<PathBuf>> {
    // MAX_PATH characters is what Windows documents for this call.
    let mut path = [0u16; 260];
    // SAFETY: SPI_GETDESKWALLPAPER writes at most the given number of UTF-16
    // units, with the zero that ends them, into the writable buffer.
    let success =
        unsafe { SystemParametersInfoW(0x0073, path.len() as u32, path.as_mut_ptr().cast(), 0) };
    if success == 0 {
        return Err(io::Error::last_os_error());
    }
    let length = path.iter().position(|unit| *unit == 0).unwrap_or(0);
    Ok((length > 0).then(|| PathBuf::from(OsString::from_wide(&path[..length]))))
}

/// Makes the picture in `file` the signed-in user's desktop picture. Windows
/// keeps showing this file, so it has to stay where it is.
pub fn set_desktop_picture(file: &Path) -> io::Result<()> {
    let mut path: Vec<u16> = file.as_os_str().encode_wide().collect();
    if path.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a file name cannot hold a zero",
        ));
    }
    path.push(0);
    // SAFETY: SPI_SETDESKWALLPAPER reads a zero-terminated UTF-16 path, which
    // `path` is and stays for the length of the call.
    let success =
        unsafe { SystemParametersInfoW(0x0014, 0, path.as_mut_ptr().cast(), UPDATE_AND_BROADCAST) };
    if success == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// A kind of setting whose change running programs are told about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Changed {
    /// The region's formats.
    Region,
    /// The taskbar's options.
    Taskbar,
}

const fn wide<const N: usize>(text: &[u8; N]) -> [u16; N] {
    let mut units = [0u16; N];
    let mut index = 0;
    while index < N {
        units[index] = text[index] as u16;
        index += 1;
    }
    units
}
// The names Windows itself sends, each ended by a zero. They live as long as
// the program does, so a window that answers late still reads a valid name.
static INTL: [u16; 5] = wide(b"intl\0");
static TRAY_SETTINGS: [u16; 13] = wide(b"TraySettings\0");

/// Tells the programs that are running that the user's settings of one kind
/// have changed, as the Settings app does. A program that does not answer
/// within a second is passed over, and nothing is done if the telling fails:
/// the settings are in place either way and are read at the next sign-in.
pub fn announce(kind: Changed) {
    let name: &'static [u16] = match kind {
        Changed::Region => &INTL,
        Changed::Taskbar => &TRAY_SETTINGS,
    };
    // SAFETY: WM_SETTINGCHANGE (0x001A) to every top-level window (0xFFFF),
    // with a zero-terminated UTF-16 string that is never freed.
    // SMTO_ABORTIFHUNG (0x0002) skips a window that does not respond.
    unsafe {
        SendMessageTimeoutW(
            0xFFFF,
            0x001A,
            0,
            name.as_ptr(),
            0x0002,
            1000,
            std::ptr::null_mut(),
        );
    }
}

#[derive(Clone, Copy)]
pub enum Preference {
    WheelLines,
    WheelCharacters,
    TouchFeedback,
    StickyOn,
    StickyShortcut,
    StickyIndicator,
    StickySound,
    StickyLock,
    StickyTwoOff,
    FilterOn,
    FilterShortcut,
    FilterIndicator,
    FilterSound,
    ToggleOn,
}

fn metric(index: i32) -> i32 {
    // SAFETY: GetSystemMetrics accepts an integer index and returns a scalar.
    unsafe { GetSystemMetrics(index) }
}

/// True if this PC has a touch screen that is ready for use.
fn touch_present() -> bool {
    let flags = metric(94); // SM_DIGITIZER
    flags & 0x80 != 0 && flags & 3 != 0 // NID_READY and a touch digitizer
}

impl Preference {
    fn parameter(self) -> io::Result<Parameter> {
        let available = match self {
            Self::TouchFeedback => touch_present(),
            Self::WheelLines => metric(75) != 0, // SM_MOUSEWHEELPRESENT
            Self::WheelCharacters => metric(91) != 0, // SM_MOUSEHORIZONTALWHEELPRESENT
            _ => true,
        };
        if !available {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Required input hardware was not detected",
            ));
        }
        Ok(match self {
            Self::WheelLines => Parameter::new(0x0068, Input::Scalar),
            Self::WheelCharacters => Parameter::new(0x006c, Input::Scalar),
            Self::TouchFeedback => Parameter::new(0x2018, Input::Pointer),
            Self::StickyOn => Parameter::flag(0x003a, 2, 0x01),
            Self::StickyShortcut => Parameter::flag(0x003a, 2, 0x04),
            Self::StickyIndicator => Parameter::flag(0x003a, 2, 0x20),
            Self::StickySound => Parameter::flag(0x003a, 2, 0x40),
            Self::StickyLock => Parameter::flag(0x003a, 2, 0x80),
            Self::StickyTwoOff => Parameter::flag(0x003a, 2, 0x100),
            Self::FilterOn => Parameter::flag(0x0032, 6, 0x01),
            Self::FilterShortcut => Parameter::flag(0x0032, 6, 0x04),
            Self::FilterIndicator => Parameter::flag(0x0032, 6, 0x20),
            Self::FilterSound => Parameter::flag(0x0032, 6, 0x40),
            Self::ToggleOn => Parameter::flag(0x0034, 2, 0x01),
        })
    }

    pub fn read(self) -> io::Result<u32> {
        let parameter = self.parameter()?;
        Ok(parameter.value(&parameter.get()?))
    }

    pub fn replace(self, expected: u32, new: u32) -> io::Result<()> {
        let valid = |value| match self {
            Self::WheelLines => value <= 100 || value == u32::MAX,
            Self::WheelCharacters => value <= 100,
            Self::TouchFeedback => value <= 2,
            _ => value <= 1,
        };
        if !valid(expected) || !valid(new) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Invalid system setting value",
            ));
        }
        self.parameter()?.replace(expected, new)
    }
}
