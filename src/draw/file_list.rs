use ratatui::{
    style::Style,
    text::{Line, Span},
};

use crate::{
    panel::{BINARY, FileCount, Widest, counter_texts, shown_name},
    text::truncate_start,
    theme::{GREEN, OVERLAY, RED, SUBTEXT},
};

use super::pad;

const INDENT: &str = "  ";
const GAP: &str = "  ";

fn counter_spans(counts: (usize, usize)) -> Vec<Span<'static>> {
    let [added, removed] = counter_texts(counts);
    let added = added.map(|text| Span::styled(text, Style::new().fg(GREEN)));
    let removed = removed.map(|text| Span::styled(text, Style::new().fg(RED)));

    added
        .into_iter()
        .chain(removed)
        .flat_map(|counter| [Span::raw(" "), counter])
        .skip(1)
        .collect()
}

fn file_count(count: usize) -> String {
    if count == 1 {
        return "1 file".to_string();
    }

    format!("{count} files")
}

fn totals(files: &[FileCount]) -> (usize, usize) {
    files
        .iter()
        .filter_map(|file| file.counts)
        .fold((0, 0), |(added, removed), counts| (added + counts.0, removed + counts.1))
}

pub(super) fn total_line(files: &[FileCount]) -> Line<'static> {
    let mut spans = vec![Span::styled(file_count(files.len()), Style::new().fg(OVERLAY)), Span::raw(GAP)];
    spans.extend(counter_spans(totals(files)));

    Line::from(spans)
}

pub(super) fn partial_count_line(count: usize) -> Line<'static> {
    Line::styled(format!("{count}+ files"), Style::new().fg(OVERLAY))
}

fn listed_name(file: &FileCount) -> String {
    shown_name(file.old_path.as_deref(), &file.path)
}

pub(super) fn file_counter_spans(file: &FileCount) -> Vec<Span<'static>> {
    let Some(counts) = file.counts else {
        return vec![Span::styled(BINARY, Style::new().fg(OVERLAY))];
    };

    counter_spans(counts)
}

/// The width of the column of paths, which puts the counters of every file in the same column and leaves the widest ones inside `columns`.
pub(super) fn path_width(widest: Widest, columns: usize) -> usize {
    widest.name.min(columns.saturating_sub(INDENT.len() + GAP.len() + widest.counters))
}

pub(super) fn file_line(file: &FileCount, path_width: usize) -> Line<'static> {
    let path = truncate_start(&listed_name(file), path_width);
    let mut spans = vec![
        Span::raw(INDENT),
        Span::styled(pad(&path, path_width), Style::new().fg(SUBTEXT)),
        Span::raw(GAP),
    ];
    spans.extend(file_counter_spans(file));

    Line::from(spans)
}
