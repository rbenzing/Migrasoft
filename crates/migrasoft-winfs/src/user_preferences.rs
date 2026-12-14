//! Typed current-user settings supported by SystemParametersInfoW.
use std::{ffi::c_void, io, mem::size_of};

#[link(name = "user32")]
unsafe extern "system" {
    fn SystemParametersInfoW(action: u32, ui: u32, data: *mut c_void, flags: u32) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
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
                        "Release latched or locked modifier keys and preview again",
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

pub struct InputCapabilities {
    pub mouse: bool,
    pub touch: bool,
    pub pen: bool,
    pub displays: i32,
}

fn metric(index: i32) -> i32 {
    // SAFETY: GetSystemMetrics accepts an integer index and returns a scalar.
    unsafe { GetSystemMetrics(index) }
}

pub fn input_capabilities() -> InputCapabilities {
    let flags = metric(94); // SM_DIGITIZER
    InputCapabilities {
        mouse: metric(19) != 0,                      // SM_MOUSEPRESENT
        touch: flags & 0x80 != 0 && flags & 3 != 0,  // NID_READY and a touch digitizer
        pen: flags & 0x80 != 0 && flags & 0x0c != 0, // NID_READY and a pen digitizer
        displays: metric(80),                        // SM_CMONITORS
    }
}

impl Preference {
    fn parameter(self) -> io::Result<Parameter> {
        let available = match self {
            Self::TouchFeedback => input_capabilities().touch,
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
