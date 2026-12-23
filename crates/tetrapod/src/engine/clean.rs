//! Names written by other devices, made fit to be shown. A name from the
//! network can hold escape sequences for the terminal, line breaks for the log
//! or characters that reverse the text around them.

/// The longest name shown, in characters.
const LONGEST: usize = 60;

/// `text` on one line, without a character that changes how the rest is
/// displayed, cut to a length that fits anywhere. Empty when nothing is left.
pub fn name(text: &str) -> String {
    // Only the start is looked at: the sender decides how long the rest is.
    let shown: String = text
        .chars()
        .take(LONGEST * 8)
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !is_deceptive(*c))
        .collect();
    let mut words = shown.split(' ').filter(|word| !word.is_empty());
    let mut line = words.next().unwrap_or_default().to_string();
    for word in words {
        line.push(' ');
        line.push_str(word);
    }
    if line.chars().count() > LONGEST {
        line = line.chars().take(LONGEST - 1).collect();
        line.push('…');
    }
    line
}

/// Control characters, and the invisible ones that reorder or hide text. The
/// two joiners stay: Persian, Hindi and many emoji are written with them.
pub fn is_deceptive(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{AD}' | '\u{61C}' | '\u{180E}' | '\u{200B}' | '\u{200E}' | '\u{200F}'
            | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}' | '\u{E0000}'..='\u{E007F}')
}

/// The two characters that bind letters together without being seen.
pub fn is_joiner(c: char) -> bool {
    matches!(c, '\u{200C}' | '\u{200D}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_cannot_move_the_cursor_nor_reverse_the_text() {
        assert_eq!(
            name("\u{1b}[2J\u{1b}]0;x\u{7}Phone\r\nfake line"),
            "[2J]0;xPhone fake line"
        );
        assert_eq!(name("invoice\u{202E}gpj.exe"), "invoicegpj.exe");
        assert_eq!(name("  Ada's \t phone \u{200B} "), "Ada's phone");
        assert_eq!(name("\u{200B}\n"), "");
        assert_eq!(
            name("می\u{200C}خواهم 👩\u{200D}🚀"),
            "می\u{200C}خواهم 👩\u{200D}🚀"
        );
    }

    #[test]
    fn a_long_name_is_cut() {
        let cut = name(&"é".repeat(5_000_000));
        assert_eq!(cut.chars().count(), LONGEST);
        assert!(cut.ends_with('…'));
        assert_eq!(name(&"é".repeat(LONGEST)), "é".repeat(LONGEST));
    }
}
