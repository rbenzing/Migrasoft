//! Lexical Windows path-component validation for declarative adapter rules.
//! Not a substitute for handle-based containment and reparse point checks.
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
    let base = s
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    if matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return false;
    }
    for prefix in ["COM", "LPT"] {
        if let Some(suffix) = base.strip_prefix(prefix)
            && matches!(
                suffix,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        {
            return false;
        }
    }
    true
}
pub fn valid_relative(components: &[String]) -> bool {
    !components.is_empty()
        && components.len() <= 32
        && components.iter().all(|c| valid_component(c))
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
    #[test]
    fn reject_dangerous() {
        for s in [
            "", ".", "..", "a/b", "a\\b", "C:", "foo:bar", "NUL.txt", "CoM1.log", "LPT²",
            "CON .txt", "file.", "file ", "\u{0}", "CONIN$",
        ] {
            assert!(!valid_component(s), "{s:?}");
        }
    }
    #[test]
    fn boundaries() {
        assert!(valid_component(&"a".repeat(255)));
        assert!(!valid_component(&"a".repeat(256)));
        assert!(!valid_component(&"😀".repeat(128)));
        assert!(!valid_relative(&[]));
        assert!(!valid_relative(&vec!["safe".into(); 33]));
    }
}
