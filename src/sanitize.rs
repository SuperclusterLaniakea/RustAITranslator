use regex::Regex;

pub fn sanitize_text(text: &str) -> String {
    if text.is_empty() {
        return text.to_string();
    }
    let pattern = Regex::new(
        r"[\x00-\x08\x0B\x0C\x0E-\x1F\x7F-\x84\x86-\x9F\uFDD0-\uFDEF\uFFFE\uFFFF]"
    ).unwrap();
    pattern.replace_all(text, " ").to_string()
}

pub fn safe_truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        s.chars().take(max_chars).collect::<String>() + "..."
    }
}
