use super::Kind;

/// Where the next line of a hunk stands in the file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hunk {
    /// The number of sign columns of its lines.
    pub columns: usize,
    old: usize,
    new: usize,
}

fn first_line(ranges: &str, sign: char) -> usize {
    ranges
        .split_whitespace()
        .find_map(|range| range.strip_prefix(sign))
        .and_then(|range| range.split(',').next())
        .and_then(|number| number.parse().ok())
        .unwrap_or_default()
}

/// The hunk an `@@` line opens, and the function git names after its ranges, empty when it names none.
pub fn open_hunk(header: &str) -> (Hunk, &str) {
    let columns = header.chars().take_while(|&character| character == '@').count() - 1;
    let marker = &header[..=columns];
    let (ranges, function) = header[marker.len()..].split_once(marker).unwrap_or_default();
    let hunk = Hunk {
        columns,
        old: first_line(ranges, '-'),
        new: first_line(ranges, '+'),
    };

    (hunk, function.strip_prefix(' ').unwrap_or(function))
}

/// Whether a line of a hunk is one of the file, not a remark about the diff.
fn is_code(text: &str) -> bool {
    text.chars().next().is_none_or(|first| matches!(first, ' ' | '+' | '-'))
}

fn take_old(hunk: Hunk) -> (Hunk, Option<usize>) {
    if hunk.columns > 1 {
        return (hunk, None);
    }

    (Hunk { old: hunk.old + 1, ..hunk }, Some(hunk.old))
}

fn take_new(hunk: Hunk) -> (Hunk, Option<usize>) {
    (Hunk { new: hunk.new + 1, ..hunk }, Some(hunk.new))
}

fn take_both(hunk: Hunk) -> (Hunk, Option<usize>) {
    let (hunk, _) = take_old(hunk);

    take_new(hunk)
}

/// The number of a line of the hunk, and the hunk past it.
pub fn number_line(hunk: Hunk, kind: Kind, text: &str) -> (Hunk, Option<usize>) {
    if !is_code(text) {
        return (hunk, None);
    }

    match kind {
        Kind::Remove => take_old(hunk),
        Kind::Add => take_new(hunk),
        _ => take_both(hunk),
    }
}
