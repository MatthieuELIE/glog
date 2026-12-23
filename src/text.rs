use std::iter::successors;

use unicode_width::UnicodeWidthStr;

pub const ELLIPSIS: char = '…';
pub const STATUS_SEPARATOR: &str = "  ";

/// The longest start of `text` that fits in `width` columns.
pub fn fitting(text: &str, width: usize) -> &str {
    let end = text
        .char_indices()
        .map(|(index, character)| index + character.len_utf8())
        .take_while(|&end| text[..end].width() <= width)
        .last()
        .unwrap_or(0);

    &text[..end]
}

pub fn truncate(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_string();
    }

    if width == 0 {
        return String::new();
    }

    format!("{}{ELLIPSIS}", fitting(text, width - 1))
}

/// The longest end of `text` that fits in `width` columns.
fn fitting_end(text: &str, width: usize) -> &str {
    let start = text
        .char_indices()
        .rev()
        .map(|(index, _)| index)
        .take_while(|&start| text[start..].width() <= width)
        .last()
        .unwrap_or(text.len());

    &text[start..]
}

/// `text` within `width` columns, cut at its start with an ellipsis, which keeps the name of a path.
pub fn truncate_start(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_string();
    }

    if width == 0 {
        return String::new();
    }

    format!("{ELLIPSIS}{}", fitting_end(text, width - 1))
}

/// Cuts `text` after the last word that fits in `width` columns, or inside a word wider than that, into that line and the rest.
fn split_line(text: &str, width: usize) -> (&str, &str) {
    let fit = fitting(text, width);
    if let Some(rest) = text[fit.len()..].strip_prefix(' ') {
        return (fit, rest.trim_start_matches(' '));
    }

    let Some((first, _)) = fit.rsplit_once(' ') else {
        return (fit, &text[fit.len()..]);
    };

    (first, &text[first.len() + 1..])
}

/// `text` on one line of `width` columns, or on two, the second one cut with an ellipsis.
pub fn wrap_in_two(text: &str, width: usize) -> Vec<String> {
    if text.width() <= width {
        return vec![text.to_string()];
    }

    let (first, rest) = split_line(text, width);

    vec![first.to_string(), truncate(rest, width)]
}

/// The first line of `text` within `width` columns and the rest, or all of `text` when not one character fits.
fn next_line(text: &str, width: usize) -> (&str, &str) {
    if text.width() <= width || fitting(text, width).is_empty() {
        return (text, "");
    }

    split_line(text, width)
}

/// `text` on as many lines of `width` columns as it needs.
pub fn wrap(text: &str, width: usize) -> impl Iterator<Item = &str> {
    successors(Some(next_line(text, width)), move |&(_, rest)| {
        (!rest.is_empty()).then(|| next_line(rest, width))
    })
    .map(|(line, _)| line)
}

#[cfg(test)]
mod tests;
