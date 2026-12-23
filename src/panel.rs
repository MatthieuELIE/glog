use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::visible::reveal;

mod banner;
mod listing;
mod numstat;
pub use banner::{Banner, Change};
use banner::{amend, is_file_header, is_technical, open_banner};
pub use listing::{BINARY, Widest, counter_texts, shown_name};
use listing::{widen, widen_rejoined};
pub use numstat::FileCount;
use numstat::{parse_numstat, rejoin};

const TAB_STOP: usize = 4;

#[derive(Clone, Debug)]
pub enum Shown {
    Lines(Vec<String>),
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
    File(&'a FileCount),
    Banner(&'a Banner),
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
    pub text: String,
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
    /// The widths of the columns of `files`.
    pub widest: Widest,
    /// The banners of the files of the diff received so far, in the diff's order.
    pub banners: Vec<Banner>,
    /// The number of lines of `lines` that belong to the message, which the file list goes under.
    message_len: usize,
    section: Section,
    /// The number of rows under the header scrolled out of the top of the panel.
    pub scroll: usize,
    /// The number of columns of the diff scrolled out of the left of the panel.
    pub sideways: usize,
    /// The number of prefix columns of the lines of the current hunk, when inside one.
    hunk_columns: Option<usize>,
}

impl Panel {
    pub fn new(row: usize) -> Self {
        Self {
            row,
            lines: Vec::new(),
            files: Vec::new(),
            widest: Widest::default(),
            banners: Vec::new(),
            message_len: 0,
            section: Section::Message,
            scroll: 0,
            sideways: 0,
            hunk_columns: None,
        }
    }
}

fn last_sideways(panel: &Panel, panel_width: usize) -> usize {
    let widest = panel.lines.iter().map(|line| line.text.width()).max().unwrap_or(0);

    widest.saturating_sub(panel_width)
}

fn last_scroll(panel: &Panel, diff_height: usize) -> usize {
    rows(panel).count().saturating_sub(diff_height)
}

/// Brings the scroll and the sideways offset back inside the bounds the panel's size allows, after the terminal grew.
pub fn fit_panel(panel: Panel, diff_height: usize, panel_width: usize) -> Panel {
    Panel {
        scroll: panel.scroll.min(last_scroll(&panel, diff_height)),
        sideways: panel.sideways.min(last_sideways(&panel, panel_width)),
        ..panel
    }
}

/// Scrolls the diff `step` columns right or left, never past the first column or the one that puts the widest line's end at the panel's right edge.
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
pub fn scroll(panel: Panel, down: bool, step: usize, diff_height: usize) -> Panel {
    if down {
        return Panel {
            scroll: panel.scroll.saturating_add(step).min(last_scroll(&panel, diff_height)),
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

fn classify(text: &str, hunk_columns: Option<usize>) -> (Kind, Option<usize>) {
    if text.starts_with("@@") {
        return (Kind::Hunk, Some(text.chars().take_while(|&character| character == '@').count() - 1));
    }

    let Some(columns) = hunk_columns else {
        return (Kind::Context, None);
    };

    (changed_kind(&text.chars().take(columns).collect::<String>()), hunk_columns)
}

fn append(panel: Panel, kind: Kind, text: &str) -> Panel {
    let mut lines = panel.lines;
    lines.push(Line {
        kind,
        text: expand_tabs(text),
    });

    Panel { lines, ..panel }
}

/// The message ends at the NUL byte the reader asks git to write after it.
fn push_message(panel: Panel, text: &str) -> Panel {
    let Some((last, _)) = text.split_once('\0') else {
        return append(panel, Kind::Message, text);
    };

    let panel = match last {
        "" => panel,
        _ => append(panel, Kind::Message, last),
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
        hunk_columns: None,
        ..panel
    };

    append(opened, kind, "")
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

    if panel.hunk_columns.is_none() && is_technical(text) {
        return push_technical(panel, text);
    }

    let (kind, hunk_columns) = classify(text, panel.hunk_columns);

    Panel {
        hunk_columns,
        ..append(panel, kind, text)
    }
}

fn push_file(panel: Panel, text: &str) -> Panel {
    if text.is_empty() {
        return panel;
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

/// The rows under the header from the first one: the message, the file list, then the diff.
pub fn rows(panel: &Panel) -> impl Iterator<Item = Row<'_>> {
    let (message, patch) = panel.lines.split_at(panel.message_len);

    message
        .iter()
        .map(Row::Text)
        .chain(list_rows(&panel.files, !message.is_empty()))
        .chain(patch.iter().flat_map(|line| patch_rows(line, &panel.banners)))
}

/// The banner of the file the first row on screen belongs to, when that row is a line of its diff.
fn stuck_banner(panel: &Panel) -> Option<&Banner> {
    let Some(Row::Text(_)) = rows(panel).nth(panel.scroll) else {
        return None;
    };

    rows(panel)
        .take(panel.scroll)
        .filter_map(|row| match row {
            Row::Banner(banner) => Some(banner),
            _ => None,
        })
        .last()
}

/// The rows shown in the `height` rows under the header, the banner of the file being read taking the place of the first one once scrolled out.
pub fn visible_rows(panel: &Panel, height: usize) -> impl Iterator<Item = Row<'_>> {
    let stuck = stuck_banner(panel).filter(|_| height > 1).map(Row::Banner);
    let covered = usize::from(stuck.is_some());

    stuck.into_iter().chain(rows(panel).skip(panel.scroll + covered)).take(height)
}

/// The rows of one line of the diff: a banner takes a blank one above it.
fn patch_rows<'a>(line: &'a Line, banners: &'a [Banner]) -> impl Iterator<Item = Row<'a>> {
    let rows = match line.kind {
        Kind::File(index) => [Some(Row::Blank), banners.get(index).map(Row::Banner)],
        _ => [Some(Row::Text(line)), None],
    };

    rows.into_iter().flatten()
}

fn list_rows(files: &[FileCount], under_message: bool) -> impl Iterator<Item = Row<'_>> {
    let listed = !files.is_empty();
    let gap = (listed && under_message).then_some(Row::Blank);
    let total = listed.then_some(Row::Total(files));

    gap.into_iter().chain(total).chain(files.iter().map(Row::File))
}

/// Adds what the reader of `git show` sent to the panel.
pub fn receive(panel: Panel, event: Shown) -> Panel {
    match event {
        Shown::Lines(lines) => lines.iter().fold(panel, |panel, text| push_line(panel, text)),
        Shown::Done => panel,
        Shown::Failed(message) => {
            let mut lines = panel.lines;
            lines.extend(message.lines().map(|text| Line {
                kind: Kind::Failure,
                text: expand_tabs(text),
            }));

            Panel { lines, ..panel }
        }
    }
}

#[cfg(test)]
mod tests;
