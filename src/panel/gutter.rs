use super::Kind;

const MIN_NUMBER_WIDTH: usize = 3;
const SIGN_GAP: usize = 1;
const HUNK_GAP: usize = 3;

/// The columns of the line numbers when the largest one is `largest`.
pub fn number_width(largest: usize) -> usize {
    let digits = largest.checked_ilog10().map_or(1, |power| power as usize + 1);

    digits.max(MIN_NUMBER_WIDTH)
}

/// The columns a line of this kind keeps on the left of its text.
pub fn gutter_width(kind: Kind, largest: usize) -> usize {
    match kind {
        Kind::Add | Kind::Remove | Kind::Context => number_width(largest) + SIGN_GAP,
        Kind::Hunk => number_width(largest) + HUNK_GAP,
        Kind::Message | Kind::Failure | Kind::File(_) => 0,
    }
}
