use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

const TAB_STOP: usize = 4;

#[derive(Clone, Debug)]
pub enum Shown {
    Lines(Vec<String>),
    Done,
    Failed(String),
}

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
    /// Whether a file header of the diff was received, after which `@@` opens a hunk.
    in_patch: bool,
}

impl Panel {
    pub fn new(row: usize) -> Self {
        Self {
            row,
            lines: Vec::new(),
            scroll: 0,
            sideways: 0,
            hunk_columns: None,
            in_patch: false,
        }
    }
}

fn last_sideways(panel: &Panel, panel_width: usize) -> usize {
    let widest = panel.lines.iter().map(|line| line.text.width()).max().unwrap_or(0);

    widest.saturating_sub(panel_width)
}

fn last_scroll(panel: &Panel, diff_height: usize) -> usize {
    panel.lines.len().saturating_sub(diff_height)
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

fn is_file_header(text: &str) -> bool {
    ["diff --git ", "diff --cc ", "diff --combined "]
        .iter()
        .any(|prefix| text.starts_with(prefix))
}

fn classify(text: &str, in_patch: bool, hunk_columns: Option<usize>) -> (Kind, Option<usize>) {
    if is_file_header(text) {
        return (Kind::File, None);
    }

    if in_patch && text.starts_with("@@") {
        return (Kind::Hunk, Some(text.chars().take_while(|&character| character == '@').count() - 1));
    }

    let Some(columns) = hunk_columns else {
        return (Kind::Context, None);
    };

    (changed_kind(&text.chars().take(columns).collect::<String>()), hunk_columns)
}

fn push_line(panel: Panel, text: &str) -> Panel {
    let (kind, hunk_columns) = classify(text, panel.in_patch, panel.hunk_columns);
    let in_patch = panel.in_patch || kind == Kind::File;
    let mut lines = panel.lines;
    lines.push(Line {
        kind,
        text: expand_tabs(text),
    });

    Panel {
        lines,
        in_patch,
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

#[cfg(test)]
mod tests;
