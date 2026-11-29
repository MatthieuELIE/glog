use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::read::Shown;

const TAB_STOP: usize = 4;

/// The rows the header and the blank line under it take at the top of the panel.
pub const HEADER_ROWS: usize = 5;

/// What a line of the diff is, which decides its colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Add,
    Remove,
    Hunk,
    File,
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
    /// The lines of `git show` received so far, or the message of its failure.
    pub lines: Vec<Line>,
    /// The number of lines of the diff scrolled out of the top of the panel.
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
            scroll: 0,
            sideways: 0,
            hunk_columns: None,
        }
    }
}

/// Scrolls the diff `step` columns right or left, never past the first column or the one that puts the widest line's end at the panel's right edge.
pub fn scroll_sideways(panel: Panel, right: bool, step: usize, panel_width: usize) -> Panel {
    let widest = panel.lines.iter().map(|line| line.text.width()).max().unwrap_or(0);
    if right {
        return Panel {
            sideways: panel.sideways.saturating_add(step).min(widest.saturating_sub(panel_width)),
            ..panel
        };
    }

    Panel {
        sideways: panel.sideways.saturating_sub(step),
        ..panel
    }
}

/// What remains of `text` once its first `columns` display columns are cut off, a cut wide character leaving a blank.
pub fn from_column(text: &str, columns: usize) -> String {
    let mut passed = 0;
    let mut rest = String::new();
    for character in text.chars() {
        let width = character.width().unwrap_or(0);
        if passed >= columns {
            rest.push(character);
            continue;
        }

        passed += width;
        if passed > columns {
            rest.push_str(&" ".repeat(passed - columns));
        }
    }

    rest
}

/// Scrolls the diff `step` lines down or up, never past its first line or the one that fills the panel's last row.
pub fn scroll(panel: Panel, down: bool, step: usize, panel_height: usize) -> Panel {
    let last = panel.lines.len().saturating_sub(panel_height.saturating_sub(HEADER_ROWS));
    if down {
        return Panel {
            scroll: panel.scroll.saturating_add(step).min(last),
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
    for character in text.chars() {
        if character == '\t' {
            let fill = TAB_STOP - column % TAB_STOP;
            expanded.push_str(&" ".repeat(fill));
            column += fill;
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
    if text.starts_with("diff ") {
        return (Kind::File, None);
    }

    if text.starts_with("@@") {
        return (Kind::Hunk, Some(text.chars().take_while(|&character| character == '@').count() - 1));
    }

    let Some(columns) = hunk_columns else {
        return (Kind::Context, None);
    };

    (changed_kind(&text.chars().take(columns).collect::<String>()), hunk_columns)
}

fn push_line(panel: Panel, text: &str) -> Panel {
    let (kind, hunk_columns) = classify(text, panel.hunk_columns);
    let mut lines = panel.lines;
    lines.push(Line {
        kind,
        text: expand_tabs(text),
    });

    Panel {
        lines,
        hunk_columns,
        ..panel
    }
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
