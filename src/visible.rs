const INVISIBLE: [char; 14] = [
    '\u{200b}', '\u{200e}', '\u{200f}', '\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}', '\u{202e}', '\u{2060}', '\u{2066}', '\u{2067}', '\u{2068}',
    '\u{2069}', '\u{feff}',
];

/// Replaces each invisible or bidirectional format character by its code point, like `<U+202E>`.
pub fn reveal(text: &str) -> String {
    text.chars()
        .map(|character| {
            if INVISIBLE.contains(&character) {
                return format!("<U+{:04X}>", character as u32);
            }

            character.to_string()
        })
        .collect()
}
