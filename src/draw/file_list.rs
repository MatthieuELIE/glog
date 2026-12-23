use ratatui::{
    style::Style,
    text::{Line, Span},
};
use unicode_width::UnicodeWidthStr;

use crate::{
    panel::FileCount,
    text::truncate_start,
    theme::{GREEN, OVERLAY, RED, SUBTEXT},
    visible::reveal,
};

use super::pad;

const INDENT: &str = "  ";
const GAP: &str = "  ";
const BINARY: &str = "binary";

fn counter_spans((added, removed): (usize, usize)) -> Vec<Span<'static>> {
    let added = (added > 0).then(|| Span::styled(format!("+{added}"), Style::new().fg(GREEN)));
    let removed = (removed > 0).then(|| Span::styled(format!("-{removed}"), Style::new().fg(RED)));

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

fn shown_name(file: &FileCount) -> String {
    let Some(old) = &file.old_path else {
        return reveal(&file.path);
    };

    reveal(&format!("{old} → {}", file.path))
}

fn file_counter_spans(file: &FileCount) -> Vec<Span<'static>> {
    let Some(counts) = file.counts else {
        return vec![Span::styled(BINARY, Style::new().fg(OVERLAY))];
    };

    counter_spans(counts)
}

/// The width of the column of paths, which puts the counters of every file in the same column and leaves the widest ones inside `columns`.
pub(super) fn path_width(files: &[FileCount], columns: usize) -> usize {
    let widest_path = files.iter().map(|file| shown_name(file).width()).max().unwrap_or(0);
    let widest_counters = files
        .iter()
        .map(|file| file_counter_spans(file).iter().map(Span::width).sum())
        .max()
        .unwrap_or(0);

    widest_path.min(columns.saturating_sub(INDENT.len() + GAP.len() + widest_counters))
}

pub(super) fn file_line(file: &FileCount, path_width: usize) -> Line<'static> {
    let path = truncate_start(&shown_name(file), path_width);
    let mut spans = vec![
        Span::raw(INDENT),
        Span::styled(pad(&path, path_width), Style::new().fg(SUBTEXT)),
        Span::raw(GAP),
    ];
    spans.extend(file_counter_spans(file));

    Line::from(spans)
}
