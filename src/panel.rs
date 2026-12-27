use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::{text::wrap, visible::reveal};

mod banner;
mod gutter;
mod hunk;
mod listing;
mod numstat;
pub use banner::{Banner, Change};
use banner::{amend, is_file_header, is_technical, open_banner};
pub use gutter::{gutter_width, number_width};
use hunk::{Hunk, number_line, open_hunk};
pub use listing::{BINARY, Widest, counter_texts, shown_name};
use listing::{widen, widen_rejoined};
pub use numstat::FileCount;
use numstat::{parse_numstat, rejoin};

const TAB_STOP: usize = 4;

#[derive(Clone, Debug)]
pub enum Shown {
    Lines(Vec<String>),
    /// The reading stopped at its limit, with the notice that says so.
    Truncated(String),
    Done,
    Failed(String),
}

/// The part of the output of `git show` the next line belongs to.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Section {
    Message,
    Files,
    Patch,
}

/// One row of the panel under its header.
#[derive(Debug, PartialEq)]
pub enum Row<'a> {
    Text(&'a Line),
    Blank,
    Total(&'a [FileCount]),
    /// The number of files read from a list the reader did not read to its end.
    PartialCount(usize),
    File(&'a FileCount),
    Banner(&'a Banner),
    /// The part of a line of git's failure that fits in the panel's width.
    Failure(&'a str),
}

/// What a line of the message or of the diff is, which decides its colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Message,
    Add,
    Remove,
    Hunk,
    /// The place of the banner at this index of the panel's banners, on a line without text.
    File(usize),
    Context,
    Failure,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub kind: Kind,
    /// The line of the diff with its signs, or what follows the ranges of an `@@` line.
    pub text: String,
    /// The number of the line in the file, the old one of a removed line.
    pub number: Option<usize>,
    /// The number of sign columns at the start of a line of code, zero on any other line.
    pub signs: usize,
}

/// The Detail panel opened over the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    /// The row of the commit the panel shows.
    pub row: usize,
    /// The lines of the message then of the diff received so far, or the message of the failure of `git show`.
    pub lines: Vec<Line>,
    /// The files of the commit with their counters, in git's order.
    pub files: Vec<FileCount>,
    /// Whether the reading stopped inside the file list.
    partial: bool,
    /// The widths of the columns of `files`.
    pub widest: Widest,
    /// The banners of the files of the diff received so far, in the diff's order.
    pub banners: Vec<Banner>,
    /// The number of lines of `lines` that belong to the message, which the file list goes under.
    message_len: usize,
    section: Section,
    /// The number of rows under the header scrolled out of the top of the panel.
    pub scroll: usize,
    /// The number of columns of the code scrolled out of its left.
    pub sideways: usize,
    /// The current hunk, when inside one.
    hunk: Option<Hunk>,
    /// The largest line number of the diff received so far.
    pub largest_number: usize,
}

impl Panel {
    pub fn new(row: usize) -> Self {
        Self {
            row,
            lines: Vec::new(),
            files: Vec::new(),
            partial: false,
            widest: Widest::default(),
            banners: Vec::new(),
            message_len: 0,
            section: Section::Message,
            scroll: 0,
            sideways: 0,
            hunk: None,
            largest_number: 0,
        }
    }
}

fn last_sideways(panel: &Panel, panel_width: usize) -> usize {
    let widest = panel
        .lines
        .iter()
        .filter(|line| line.signs > 0)
        .map(|line| gutter_width(line.kind, panel.largest_number) + line.text.width())
        .max()
        .unwrap_or(0);

    widest.saturating_sub(panel_width)
}

fn last_scroll(panel: &Panel, diff_height: usize, panel_width: usize) -> usize {
    rows(panel, panel_width).count().saturating_sub(diff_height)
}

/// Brings the scroll and the sideways offset back inside the bounds the panel's size allows, after the terminal grew.
pub fn fit_panel(panel: Panel, diff_height: usize, panel_width: usize) -> Panel {
    Panel {
        scroll: panel.scroll.min(last_scroll(&panel, diff_height, panel_width)),
        sideways: panel.sideways.min(last_sideways(&panel, panel_width)),
        ..panel
    }
}

/// Scrolls the code `step` columns right or left, never past the first column or the one that puts the widest line of code's end at the panel's right edge.
pub fn scroll_sideways(panel: Panel, right: bool, step: usize, panel_width: usize) -> Panel {
    if right {
        return Panel {
            sideways: panel.sideways.saturating_add(step).min(last_sideways(&panel, panel_width)),
            ..panel
        };
    }

    Panel {
        sideways: panel.sideways.saturating_sub(step),
        ..panel
    }
}

/// Scrolls the diff `step` lines down or up, never past its first line or the one that fills the panel's last row.
pub fn scroll(panel: Panel, down: bool, step: usize, diff_height: usize, panel_width: usize) -> Panel {
    if down {
        return Panel {
            scroll: panel.scroll.saturating_add(step).min(last_scroll(&panel, diff_height, panel_width)),
            ..panel
        };
    }

    Panel {
        scroll: panel.scroll.saturating_sub(step),
        ..panel
    }
}

fn expand_tabs(text: &str) -> String {
    let mut expanded = String::new();
    let mut column = 0;
    for character in reveal(text).chars() {
        if character == '\t' {
            let fill = TAB_STOP - column % TAB_STOP;
            expanded.push_str(&" ".repeat(fill));
            column += fill;
            continue;
        }

        if character.is_control() {
            continue;
        }

        expanded.push(character);
        column += character.width().unwrap_or(0);
    }

    expanded
}

fn changed_kind(prefix: &str) -> Kind {
    if prefix.contains('+') {
        return Kind::Add;
    }

    if prefix.contains('-') {
        return Kind::Remove;
    }

    Kind::Context
}

fn append(panel: Panel, kind: Kind, text: &str, number: Option<usize>, signs: usize) -> Panel {
    let mut lines = panel.lines;
    lines.push(Line {
        kind,
        text: expand_tabs(text),
        number,
        signs,
    });

    Panel { lines, ..panel }
}

/// Appends a line that has no number and no signs.
fn append_plain(panel: Panel, kind: Kind, text: &str) -> Panel {
    append(panel, kind, text, None, 0)
}

fn append_message(panel: Panel, text: &str) -> Panel {
    append_plain(panel, Kind::Message, text)
}

fn push_hunk(panel: Panel, header: &str) -> Panel {
    let (hunk, function) = open_hunk(header);

    Panel {
        hunk: Some(hunk),
        ..append_plain(panel, Kind::Hunk, function)
    }
}

fn push_code(panel: Panel, text: &str) -> Panel {
    let Some(hunk) = panel.hunk else {
        return append_plain(panel, Kind::Context, text);
    };
    let kind = changed_kind(&text.chars().take(hunk.columns).collect::<String>());
    let (hunk, signs, number) = number_line(hunk, kind, text);

    Panel {
        hunk: Some(hunk),
        largest_number: panel.largest_number.max(number.unwrap_or_default()),
        ..append(panel, kind, text, number, signs)
    }
}

/// The message ends at the NUL byte the reader asks git to write after it.
fn push_message(panel: Panel, text: &str) -> Panel {
    let Some((last, _)) = text.split_once('\0') else {
        return append_message(panel, text);
    };

    let panel = match last {
        "" => panel,
        _ => append_message(panel, last),
    };

    Panel {
        message_len: panel.lines.len(),
        section: Section::Files,
        ..panel
    }
}

fn push_banner(panel: Panel, header: &str) -> Panel {
    let banner = open_banner(header);
    let widest = widen_rejoined(panel.widest, &panel.files, &banner.path);
    let files = rejoin(panel.files, &banner.path);
    let mut banners = panel.banners;
    let kind = Kind::File(banners.len());
    banners.push(banner);
    let opened = Panel {
        files,
        widest,
        banners,
        hunk: None,
        ..panel
    };

    append_plain(opened, kind, "")
}

/// Keeps git's technical line out of the lines, adding what it says to the banner it follows.
fn push_technical(panel: Panel, text: &str) -> Panel {
    let mut banners = panel.banners;
    if let Some(banner) = banners.pop() {
        banners.push(amend(banner, text));
    }

    Panel { banners, ..panel }
}

fn push_patch(panel: Panel, text: &str) -> Panel {
    let panel = Panel {
        section: Section::Patch,
        ..panel
    };
    if is_file_header(text) {
        return push_banner(panel, text);
    }

    if panel.hunk.is_none() && is_technical(text) {
        return push_technical(panel, text);
    }

    if text.starts_with("@@") {
        return push_hunk(panel, text);
    }

    push_code(panel, text)
}

/// git writes a blank line before the file list and another after it.
fn push_list_edge(panel: Panel) -> Panel {
    if panel.files.is_empty() {
        return panel;
    }

    Panel {
        section: Section::Patch,
        ..panel
    }
}

fn push_file(panel: Panel, text: &str) -> Panel {
    if text.is_empty() {
        return push_list_edge(panel);
    }

    let Some(file) = parse_numstat(text) else {
        return push_patch(panel, text);
    };
    let widest = widen(panel.widest, &file);
    let mut files = panel.files;
    files.push(file);

    Panel { files, widest, ..panel }
}

fn push_line(panel: Panel, text: &str) -> Panel {
    match panel.section {
        Section::Message => push_message(panel, text),
        Section::Files => push_file(panel, text),
        Section::Patch => push_patch(panel, text),
    }
}

/// The rows under the header from the first one: the message, the file list, then the diff, a failure of git wrapped to `panel_width`.
pub fn rows(panel: &Panel, panel_width: usize) -> impl Iterator<Item = Row<'_>> {
    let (message, patch) = panel.lines.split_at(panel.message_len);

    message
        .iter()
        .map(Row::Text)
        .chain(list_rows(panel, !message.is_empty()))
        .chain(patch.iter().flat_map(move |line| patch_rows(line, &panel.banners, panel_width)))
}

/// The banner of the file the first row on screen belongs to, when that row is a line of its diff.
fn stuck_banner(panel: &Panel, panel_width: usize) -> Option<&Banner> {
    let Some(Row::Text(_) | Row::Failure(_)) = rows(panel, panel_width).nth(panel.scroll) else {
        return None;
    };

    rows(panel, panel_width)
        .take(panel.scroll)
        .filter_map(|row| match row {
            Row::Banner(banner) => Some(banner),
            _ => None,
        })
        .last()
}

/// The rows shown in the `height` rows under the header, the banner of the file being read taking the place of the first one once scrolled out.
pub fn visible_rows(panel: &Panel, height: usize, panel_width: usize) -> impl Iterator<Item = Row<'_>> {
    let stuck = stuck_banner(panel, panel_width).filter(|_| height > 1).map(Row::Banner);
    let covered = usize::from(stuck.is_some());

    stuck
        .into_iter()
        .chain(rows(panel, panel_width).skip(panel.scroll + covered))
        .take(height)
}

/// The rows of one line of the diff: a banner takes a blank one above it, a failure as many as its text needs.
fn patch_rows<'a>(line: &'a Line, banners: &'a [Banner], panel_width: usize) -> impl Iterator<Item = Row<'a>> {
    let rows = match line.kind {
        Kind::File(index) => [Some(Row::Blank), banners.get(index).map(Row::Banner)],
        Kind::Failure => [None, None],
        _ => [Some(Row::Text(line)), None],
    };
    let failure = (line.kind == Kind::Failure).then(|| wrap(&line.text, panel_width));

    rows.into_iter().flatten().chain(failure.into_iter().flatten().map(Row::Failure))
}

/// The first row of the file list.
fn list_head(panel: &Panel) -> Row<'_> {
    if panel.partial {
        return Row::PartialCount(panel.files.len());
    }

    Row::Total(&panel.files)
}

fn list_rows(panel: &Panel, under_message: bool) -> impl Iterator<Item = Row<'_>> {
    let listed = !panel.files.is_empty();
    let gap = (listed && under_message).then_some(Row::Blank);
    let head = listed.then(|| list_head(panel));

    gap.into_iter().chain(head).chain(panel.files.iter().map(Row::File))
}

fn mark_truncated(panel: Panel, notice: &str) -> Panel {
    Panel {
        partial: panel.section == Section::Files,
        ..append_plain(panel, Kind::Context, notice)
    }
}

fn append_failure(panel: Panel, message: &str) -> Panel {
    message.lines().fold(panel, |panel, text| append_plain(panel, Kind::Failure, text))
}

/// Adds what the reader of `git show` sent to the panel.
pub fn receive(panel: Panel, event: Shown) -> Panel {
    match event {
        Shown::Lines(lines) => lines.iter().fold(panel, |panel, text| push_line(panel, text)),
        Shown::Truncated(notice) => mark_truncated(panel, &notice),
        Shown::Done => panel,
        Shown::Failed(message) => append_failure(panel, &message),
    }
}

#[cfg(test)]
mod tests;
