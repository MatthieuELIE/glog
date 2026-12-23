use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};
use unicode_width::UnicodeWidthStr;

use crate::{
    panel::{Banner, Change, FileCount, shown_name},
    text::truncate_start,
    theme::{OVERLAY, SURFACE0, TEXT},
};

use super::{file_list::file_counter_spans, pad};

const EDGE: &str = " ";
const GAP: &str = "  ";

fn note(change: Option<&Change>) -> String {
    match change {
        None => String::new(),
        Some(Change::New) => " new".to_string(),
        Some(Change::Deleted) => " deleted".to_string(),
        Some(Change::Mode { old, new }) => format!(" mode {old} → {new}"),
    }
}

fn counters_of(banner: &Banner, files: &[FileCount]) -> Vec<Span<'static>> {
    files
        .iter()
        .find(|file| file.path == banner.path)
        .map(file_counter_spans)
        .unwrap_or_default()
}

/// The banner of a file across `columns`: its name, what happens to it, then its counters against the right edge.
pub(super) fn banner_line(banner: &Banner, files: &[FileCount], columns: usize) -> Line<'static> {
    let counters = counters_of(banner, files);
    let counters_width: usize = counters.iter().map(Span::width).sum();
    let note = note(banner.change.as_ref());
    let fixed = 2 * EDGE.width() + note.width() + counters_width;
    let name = truncate_start(
        &shown_name(banner.old_path.as_deref(), &banner.path),
        columns.saturating_sub(fixed).saturating_sub(GAP.width()),
    );
    let padding = pad("", columns.saturating_sub(fixed).saturating_sub(name.width()));

    let mut spans = vec![
        Span::raw(EDGE),
        Span::styled(name, Style::new().fg(TEXT).add_modifier(Modifier::BOLD)),
        Span::styled(note, Style::new().fg(OVERLAY)),
        Span::raw(padding),
    ];
    spans.extend(counters);
    spans.push(Span::raw(EDGE));

    Line::from(spans).style(Style::new().bg(SURFACE0))
}
