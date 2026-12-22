use unicode_width::UnicodeWidthStr;

pub const ELLIPSIS: char = '…';
pub const STATUS_SEPARATOR: &str = "  ";

pub fn truncate(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_string();
    }

    let mut kept = String::new();
    for character in text.chars() {
        kept.push(character);
        if kept.width() >= width {
            kept.pop();
            break;
        }
    }

    if width > 0 {
        kept.push(ELLIPSIS);
    }

    kept
}
