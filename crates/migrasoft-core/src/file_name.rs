//! Whether a name can be one file or folder name on Windows. A check of the
//! text only: it does not look at the disk.

/// True if `s` can be the name of a file or folder on Windows 11.
///
/// A few names are not files at all but devices: `NUL`, `CON`, `COM1` and
/// the like. Windows 11 treats them so only when they are the whole name, so
/// `aux.h` and `nul.txt` are ordinary files, as they are on this app's only
/// platform. Older versions of Windows also reserved them with an extension.
pub fn valid_component(s: &str) -> bool {
    if s.is_empty()
        || s.encode_utf16().count() > 255
        || s.ends_with(' ')
        || s.ends_with('.')
        || s.chars()
            .any(|c| c.is_control() || "\\/:*?\"<>|".contains(c))
    {
        return false;
    }
    let name = s.to_ascii_uppercase();
    if matches!(
        name.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return false;
    }
    for prefix in ["COM", "LPT"] {
        if let Some(number) = name.strip_prefix(prefix)
            && matches!(
                number,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        {
            return false;
        }
    }
    true
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normal() {
        for s in ["settings.json", "My App", "日本語", "COM10", "auxiliary"] {
            assert!(valid_component(s));
        }
    }
    /// Checked on Windows 11: each of these is created as an ordinary file.
    #[test]
    fn a_device_name_with_an_extension_is_an_ordinary_file() {
        for s in [
            "aux.h",
            "NUL.txt",
            "CoM1.log",
            "con.log",
            "nul.tar.gz",
            "LPT9.x",
            "PRN.md",
            "CON .txt",
            "conin$.txt",
        ] {
            assert!(valid_component(s), "{s:?}");
        }
    }
    #[test]
    fn reject_dangerous() {
        for s in [
            "", ".", "..", "a/b", "a\\b", "C:", "foo:bar", "NUL", "nul", "CoM1", "LPT²", "aux",
            "file.", "file ", "\u{0}", "CONIN$", "conout$",
        ] {
            assert!(!valid_component(s), "{s:?}");
        }
    }
    #[test]
    fn boundaries() {
        assert!(valid_component(&"a".repeat(255)));
        assert!(!valid_component(&"a".repeat(256)));
        assert!(!valid_component(&"😀".repeat(128)));
    }
}
