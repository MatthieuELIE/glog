use ratatui::{
    style::Style,
    text::{Line, Span},
};

use crate::{
    panel::{self, Kind, Panel, gutter_width, number_width},
    theme::OVERLAY,
};

use super::{diff_style, filling, from_column};

const HUNK_MARK: &str = "⋯";

fn gutter_label(line: &panel::Line) -> String {
    if line.kind == Kind::Hunk {
        return HUNK_MARK.to_string();
    }

    line.number.map(|number| number.to_string()).unwrap_or_default()
}

/// The number of the line, or the mark of a hunk, against the right of the number column.
fn gutter(line: &panel::Line, largest: usize) -> String {
    let width = gutter_width(line.kind, largest);
    if width == 0 {
        return String::new();
    }

    let numbers = number_width(largest);
    let label = gutter_label(line);

    format!("{:<width$}", format!("{label:>numbers$}"))
}

/// The text of the line once `sideways` columns of its code are slid out: its signs stay, and so does a line that is not code.
fn slid(line: &panel::Line, sideways: usize) -> String {
    if line.signs == 0 {
        return line.text.clone();
    }

    let end = line.text.char_indices().nth(line.signs).map_or(line.text.len(), |(index, _)| index);
    let (signs, code) = line.text.split_at(end);

    format!("{signs}{}", from_column(code, sideways))
}

/// A line of the message or of the diff across `columns`, only its code sliding sideways.
pub(super) fn text_line(line: &panel::Line, panel: &Panel, columns: usize) -> Line<'static> {
    let gutter = gutter(line, panel.largest_number);
    let room = columns.saturating_sub(gutter_width(line.kind, panel.largest_number));
    let text = filling(&slid(line, panel.sideways), room);
    let style = diff_style(line.kind);

    Line::from(vec![
        Span::styled(gutter, style.patch(Style::new().fg(OVERLAY))),
        Span::styled(text, style),
    ])
}
