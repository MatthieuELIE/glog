use ratatui::layout::{Margin, Rect};

pub const CELLS_PER_LANE: usize = 2;
pub const EDGE_CELLS: usize = 2;
pub const MIN_DIMMED_WINDOW: usize = 5;
pub const STATUS_ROWS: u16 = 1;
const PANEL_PERCENT: usize = 60;
const FULL_PANEL_BELOW: u16 = 100;
const PANEL_EDGE_ROWS: u16 = 1;
const FRAME_SIDE_COLUMNS: u16 = 2;

pub fn list_height(terminal_height: usize) -> usize {
    terminal_height.saturating_sub(usize::from(STATUS_ROWS))
}

pub fn graph_width(max_lanes: usize) -> usize {
    (CELLS_PER_LANE * max_lanes).saturating_sub(1)
}

pub fn window_width(graph_width: usize, terminal_width: usize) -> usize {
    graph_width.min(terminal_width / 4)
}

pub fn max_offset(max_lanes: usize, terminal_width: usize) -> usize {
    let graph_width = graph_width(max_lanes);

    graph_width
        .saturating_sub(window_width(graph_width, terminal_width))
        .div_ceil(CELLS_PER_LANE)
}

pub fn reveal_offset(offset: usize, node_column: usize, max_lanes: usize, terminal_width: usize) -> usize {
    let graph_width = graph_width(max_lanes);
    let window_width = window_width(graph_width, terminal_width);
    let cell = node_column * CELLS_PER_LANE;
    let (first, last) = reveal_range(cell, graph_width, window_width);

    offset.max(first).min(last).min(max_offset(max_lanes, terminal_width))
}

fn reveal_range(cell: usize, graph_width: usize, window_width: usize) -> (usize, usize) {
    if window_width < MIN_DIMMED_WINDOW {
        return ((cell + 1).saturating_sub(window_width).div_ceil(CELLS_PER_LANE), cell / CELLS_PER_LANE);
    }

    let without_right_edge = graph_width.saturating_sub(window_width);
    let with_right_edge = (cell + 1 + EDGE_CELLS).saturating_sub(window_width);

    (
        without_right_edge.min(with_right_edge).div_ceil(CELLS_PER_LANE),
        cell.saturating_sub(EDGE_CELLS) / CELLS_PER_LANE,
    )
}

pub fn panel_width(width: u16) -> u16 {
    if width < FULL_PANEL_BELOW {
        return width;
    }

    u16::try_from(usize::from(width) * PANEL_PERCENT / 100).unwrap_or(width)
}

/// Whether a terminal `width` columns wide leaves room beside the panel to frame it.
pub fn panel_framed(width: u16) -> bool {
    width >= FULL_PANEL_BELOW
}

fn panel_side_columns(width: u16) -> u16 {
    if panel_framed(width) {
        return FRAME_SIDE_COLUMNS;
    }

    0
}

/// What `panel` keeps for its content inside its frame and blank columns, or between its two blank rows, in a terminal `width` columns wide.
pub fn panel_inner(panel: Rect, width: u16) -> Rect {
    panel.inner(Margin::new(panel_side_columns(width), PANEL_EDGE_ROWS))
}

pub fn panel_columns(terminal_width: usize) -> usize {
    let width = u16::try_from(terminal_width).unwrap_or(u16::MAX);

    usize::from(panel_width(width).saturating_sub(2 * panel_side_columns(width)))
}

/// The rows inside the panel's frame or blank rows in a terminal `terminal_height` rows high.
pub fn panel_rows(terminal_height: usize) -> usize {
    list_height(terminal_height).saturating_sub(usize::from(2 * PANEL_EDGE_ROWS))
}

/// The rows of the header under the subject: the author, date and hash line, then a blank one.
const ROWS_UNDER_SUBJECT: usize = 2;

/// The rows of the diff the panel shows in a terminal `terminal_height` rows high, under a subject of `subject_rows` rows.
pub fn panel_diff_rows(terminal_height: usize, subject_rows: usize) -> usize {
    panel_rows(terminal_height).saturating_sub(subject_rows + ROWS_UNDER_SUBJECT)
}
