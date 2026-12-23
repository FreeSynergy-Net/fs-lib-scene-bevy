//! Pattern: Sanitizer – what the runner says about a failure goes to a log as ONE bounded line, whatever the engine or a model put in it.

/// The most bytes of one line of the runner's log about a failure.
pub const LOG_LINE_BYTES: usize = 2048;

/// `text` as one line for a log: control characters, line breaks and direction marks become `?`, and the line is cut at
/// [`LOG_LINE_BYTES`] on a character edge, the cut marked with an ellipsis.
#[must_use]
pub fn log_line(text: &str) -> String {
    let mut line = String::new();
    for c in text.chars() {
        let hidden = c.is_control()
            || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{061C}' | '\u{FEFF}');
        let c = if hidden { '?' } else { c };
        if line.len() + c.len_utf8() > LOG_LINE_BYTES {
            line.push('\u{2026}');
            break;
        }
        line.push(c);
    }
    line
}

#[cfg(test)]
mod tests {
    use super::{LOG_LINE_BYTES, log_line};

    #[test]
    fn breaks_controls_and_direction_marks_are_masked() {
        assert_eq!(
            log_line("a\nb\r\x1b[31mc\u{202e}d\u{200b}e"),
            "a?b??[31mc?d?e"
        );
    }

    #[test]
    fn a_long_error_is_cut_on_a_character_edge_and_marked() {
        let long = "ä".repeat(LOG_LINE_BYTES);
        let line = log_line(&long);
        assert!(line.len() <= LOG_LINE_BYTES + '\u{2026}'.len_utf8());
        assert!(line.ends_with('\u{2026}') && line.starts_with('ä'));
        assert_eq!(log_line("short"), "short", "a short text stays as it is");
        let exact = "x".repeat(LOG_LINE_BYTES);
        assert_eq!(log_line(&exact), exact, "exactly the limit is not cut");
    }
}
