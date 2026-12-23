use super::wrap;

fn wrapped(text: &str, width: usize) -> Vec<&str> {
    wrap(text, width).collect()
}

#[test]
fn a_text_as_wide_as_the_line_or_empty_stays_on_one_line() {
    assert_eq!(wrapped("ab cd", 5), ["ab cd"]);
    assert_eq!(wrapped("", 5), [""]);
}

#[test]
fn a_line_too_narrow_for_one_character_takes_the_whole_text() {
    assert_eq!(wrapped("ab", 0), ["ab"]);
    assert_eq!(wrapped("a\u{5c71}b", 1), ["a", "\u{5c71}b"]);
}
