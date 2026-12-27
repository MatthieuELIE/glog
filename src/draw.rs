use std::ops::Range;

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, List, ListItem, Paragraph},
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::{
    date::relative,
    geometry::{
        CELLS_PER_LANE, EDGE_CELLS, MIN_DIMMED_WINDOW, STATUS_ROWS, graph_width, panel_columns, panel_framed, panel_inner, panel_width, window_width,
    },
    history::{History, SHORT_HASH_WIDTH},
    lanes::{Cell, advance, cells},
    nav::{Loading, Session},
    panel::{Kind, Panel, Row, visible_rows},
    parse::{Ref, RefKind},
    search::{Search, find, find_in_hash},
    slide,
    status::{StatusContext, render_status},
    text::{fitting, truncate, wrap_in_two},
    theme::{BASE, BLUE, DARK_GREEN, DARK_RED, GREEN, LANE_COLORS, MANTLE, OVERLAY, RED, SUBTEXT, SURFACE0, SURFACE1, TEXT, YELLOW},
};

mod banner;
mod code;
mod file_list;
use banner::banner_line;
use code::text_line;
use file_list::{file_line, partial_count_line, path_width, total_line};

const DATE_WIDTH: usize = 4;
const AUTHOR_WIDTH: usize = 15;
const SEPARATORS_WIDTH: usize = 4;
const META_SEPARATOR: &str = " · ";

fn pad(text: &str, width: usize) -> String {
    let padding = width.saturating_sub(text.width());

    format!("{text}{}", " ".repeat(padding))
}

/// What remains of `text` once its first `columns` display columns are cut off, a cut wide character leaving a blank.
fn from_column(text: &str, columns: usize) -> String {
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

/// `text` cut or padded to exactly `columns`, so that its background reaches the right edge.
fn filling(text: &str, columns: usize) -> String {
    pad(fitting(text, columns), columns)
}

fn lane_color(color: u32) -> Color {
    LANE_COLORS[color as usize % LANE_COLORS.len()]
}

fn is_dimmed(index: usize, cell_count: usize, dims_left: bool, dims_right: bool) -> bool {
    dims_left && index < EDGE_CELLS || dims_right && index + EDGE_CELLS >= cell_count
}

fn cell_style(cell: &Cell, dimmed: bool) -> Style {
    if dimmed {
        return Style::new().fg(SURFACE1);
    }

    Style::new().fg(lane_color(cell.color))
}

fn graph_spans(cells: &[Cell], offset: usize, graph_width: usize, window_width: usize) -> Vec<Span<'static>> {
    let start = offset * CELLS_PER_LANE;
    let dims_edges = window_width >= MIN_DIMMED_WINDOW;
    let dims_left = dims_edges && offset > 0;
    let dims_right = dims_edges && start + window_width < graph_width;
    let mut spans: Vec<Span<'static>> = cells
        .iter()
        .enumerate()
        .map(|(index, cell)| {
            Span::styled(
                cell.symbol.to_string(),
                cell_style(cell, is_dimmed(index, cells.len(), dims_left, dims_right)),
            )
        })
        .collect();

    spans.push(Span::raw(" ".repeat(window_width.saturating_sub(spans.len()))));

    spans
}

fn badge_style(reference: &Ref, node_color: u32) -> Style {
    match reference.kind {
        RefKind::Head => Style::new().fg(BASE).bg(TEXT).add_modifier(Modifier::BOLD),
        RefKind::HeadBranch => Style::new().fg(BASE).bg(lane_color(node_color)).add_modifier(Modifier::BOLD),
        RefKind::Local => Style::new().fg(BASE).bg(lane_color(node_color)),
        RefKind::Remote => Style::new().fg(SUBTEXT).bg(SURFACE1),
        RefKind::Tag => Style::new().fg(BASE).bg(YELLOW),
    }
}

fn badge_label(reference: &Ref) -> String {
    match reference.kind {
        RefKind::Tag => format!(" ◆ {} ", reference.name),
        _ => format!(" {} ", reference.name),
    }
}

fn marked(text: &str, range: Option<Range<usize>>, style: Style, mark: Style) -> Vec<Span<'static>> {
    let Some(range) = range else {
        return vec![Span::styled(text.to_string(), style)];
    };

    vec![
        Span::styled(text[..range.start].to_string(), style),
        Span::styled(text[range.clone()].to_string(), mark),
        Span::styled(text[range.end..].to_string(), style),
    ]
}

fn plain_mark(style: Style) -> Style {
    style.fg(BASE).bg(YELLOW)
}

fn badge_spans(refs: &[Ref], node_color: u32, query: &str) -> Vec<Span<'static>> {
    refs.iter()
        .flat_map(|reference| {
            let label = badge_label(reference);
            let style = badge_style(reference, node_color);
            let name_start = label.len() - reference.name.len() - 1;
            let range = find(&reference.name, query).map(|range| range.start + name_start..range.end + name_start);
            let mut spans = marked(&label, range, style, style.add_modifier(Modifier::BOLD | Modifier::UNDERLINED));
            spans.push(Span::raw(" "));

            spans
        })
        .collect()
}

fn marked_query(search: Option<&Search>, row: usize) -> &str {
    let Some(search) = search else {
        return "";
    };
    if search.matches.binary_search(&row).is_err() {
        return "";
    }

    &search.query
}

fn subject_style(selected: bool) -> Style {
    let style = Style::new().fg(TEXT);
    if selected {
        return style.add_modifier(Modifier::BOLD);
    }

    style
}

fn commit_line(
    history: &History,
    row: usize,
    graph: Vec<Span<'static>>,
    badges: Vec<Span<'static>>,
    date: &str,
    subject: Vec<Span<'static>>,
    query: &str,
) -> Line<'static> {
    let hash = history.short_hash(row);
    let hash_style = Style::new().fg(OVERLAY);
    let author = truncate(history.author(row), AUTHOR_WIDTH);
    let author_style = Style::new().fg(SUBTEXT);

    let mut spans = graph;
    spans.push(Span::raw(" "));
    spans.extend(marked(hash, find_in_hash(hash, query), hash_style, plain_mark(hash_style)));
    spans.extend([
        Span::raw(" "),
        Span::styled(pad(date, DATE_WIDTH), Style::new().fg(OVERLAY)),
        Span::raw(" "),
    ]);
    spans.extend(marked(
        &pad(&author, AUTHOR_WIDTH),
        find(&author, query),
        author_style,
        plain_mark(author_style),
    ));
    spans.push(Span::raw(" "));
    spans.extend(badges);
    spans.extend(subject);

    Line::from(spans)
}

fn subject_spans(subject: &str, width: usize, style: Style, query: &str) -> Vec<Span<'static>> {
    let shown = truncate(subject, width);

    marked(&shown, find(&shown, query), style, plain_mark(style))
}

fn is_head(refs: &[Ref]) -> bool {
    refs.iter().any(|reference| matches!(reference.kind, RefKind::Head | RefKind::HeadBranch))
}

/// The full hash of the commit when it fits in `room` columns, its short hash otherwise.
fn fitting_hash(history: &History, row: usize, room: usize) -> String {
    let full = history.full_hash(row);
    if full.width() <= room {
        return full;
    }

    history.short_hash(row).to_string()
}

fn meta_line(history: &History, row: usize, now: i64, columns: usize) -> Line<'static> {
    let date = relative(now, history.time(row));
    let room = columns.saturating_sub(date.width() + 2 * META_SEPARATOR.width());
    let author = truncate(history.author(row), room.saturating_sub(SHORT_HASH_WIDTH));
    let hash = fitting_hash(history, row, room.saturating_sub(author.width()));
    let dim = Style::new().fg(OVERLAY);

    Line::from(vec![
        Span::styled(author, Style::new().fg(SUBTEXT)),
        Span::styled(META_SEPARATOR, dim),
        Span::styled(date, dim),
        Span::styled(META_SEPARATOR, dim),
        Span::styled(hash, dim),
    ])
}

fn header_lines(history: &History, row: usize, now: i64, columns: usize) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> = wrap_in_two(history.subject(row), columns)
        .into_iter()
        .map(|line| Line::styled(line, subject_style(true)))
        .collect();
    lines.extend([meta_line(history, row, now, columns), Line::default()]);

    lines
}

fn diff_style(kind: Kind) -> Style {
    match kind {
        Kind::Add => Style::new().fg(GREEN).bg(DARK_GREEN),
        Kind::Remove => Style::new().fg(RED).bg(DARK_RED),
        Kind::Failure => Style::new().fg(RED),
        Kind::Hunk => Style::new().fg(BLUE),
        Kind::Context | Kind::File(_) => Style::new().fg(SUBTEXT),
        Kind::Message => Style::new().fg(TEXT),
    }
}

/// The frame's sides still on screen while `hidden` columns of the panel are past the right edge.
fn frame_borders(hidden: u16) -> Borders {
    if hidden > 0 {
        return Borders::ALL - Borders::RIGHT;
    }

    Borders::ALL
}

fn panel_block(terminal_width: u16, hidden: u16) -> Block<'static> {
    let block = Block::new().style(Style::new().bg(MANTLE));
    if !panel_framed(terminal_width) {
        return block;
    }

    block
        .borders(frame_borders(hidden))
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(SURFACE1))
}

fn row_line(row: Row, panel: &Panel, path_width: usize, columns: usize) -> Line<'static> {
    match row {
        Row::Text(line) => text_line(line, panel, columns),
        Row::Blank => Line::default(),
        Row::Total(files) => total_line(files),
        Row::PartialCount(count) => partial_count_line(count),
        Row::File(file) => file_line(file, path_width),
        Row::Banner(banner) => banner_line(banner, &panel.files, columns),
        Row::Failure(text) => Line::styled(text.to_string(), diff_style(Kind::Failure)),
    }
}

fn panel_lines(history: &History, panel: &Panel, now: i64, columns: usize, height: usize) -> Vec<Line<'static>> {
    let mut lines = header_lines(history, panel.row, now, columns);
    let path_width = path_width(panel.widest, columns);
    let diff_height = height.saturating_sub(lines.len());
    lines.extend(visible_rows(panel, diff_height, columns).map(|row| row_line(row, panel, path_width, columns)));

    lines
}

fn render_panel(frame: &mut Frame, list_area: Rect, panel: &Panel, hidden: u16, history: &History, now: i64) {
    let [_, full] = Layout::horizontal([Constraint::Fill(1), Constraint::Length(panel_width(list_area.width))]).areas(list_area);
    let area = Rect { x: full.x + hidden, ..full };
    let shown = area.intersection(list_area);
    let content = panel_inner(area, list_area.width).intersection(list_area);
    let columns = panel_columns(usize::from(list_area.width));
    let lines = panel_lines(history, panel, now, columns, usize::from(content.height));

    frame.render_widget(Clear, shown);
    frame.render_widget(panel_block(list_area.width, hidden), shown);
    frame.render_widget(Paragraph::new(lines), content);
}

fn render_list(frame: &mut Frame, list_area: Rect, history: &History, session: &Session, now: i64) {
    let view = session.view;
    let graph_width = graph_width(history.max_lanes());
    let terminal_width = usize::from(list_area.width);
    let window_width = window_width(graph_width, terminal_width);
    let fixed_width = window_width + SHORT_HASH_WIDTH + DATE_WIDTH + AUTHOR_WIDTH + SEPARATORS_WIDTH;
    let message_width = terminal_width.saturating_sub(fixed_width);
    let visible = view.top..history.len().min(view.top + usize::from(list_area.height));
    let drawn_cells = window_width.min(graph_width.saturating_sub(view.offset * CELLS_PER_LANE));

    let mut lanes = history.lanes_before(view.top);
    let mut items = Vec::new();
    for row in visible {
        let lane_row = history.lane_row(row);
        let cells = cells(&lanes, &lane_row, is_head(history.refs(row)), view.offset, drawn_cells);
        let graph = graph_spans(&cells, view.offset, graph_width, window_width);
        let selected = row == view.selected;
        let query = marked_query(session.search.as_ref(), row);
        let date = relative(now, history.time(row));
        let badges = badge_spans(history.refs(row), lane_row.color, query);
        let badges_width: usize = badges.iter().map(Span::width).sum();
        let subject = subject_spans(
            history.subject(row),
            message_width.saturating_sub(badges_width),
            subject_style(selected),
            query,
        );
        let line = commit_line(history, row, graph, badges, &date, subject, query);
        let mut item = ListItem::new(line);
        if selected {
            item = item.style(Style::new().bg(SURFACE0));
        }
        items.push(item);
        lanes = advance(lanes, &lane_row);
    }

    frame.render_widget(List::new(items), list_area);
}

pub fn render(frame: &mut Frame, history: &History, session: &Session, loading: &Loading, context: &StatusContext, now: i64) {
    let [list_area, status_area] = Layout::vertical([Constraint::Fill(1), Constraint::Length(STATUS_ROWS)]).areas(frame.area());

    render_status(frame, status_area, history, session, loading, context);
    render_list(frame, list_area, history, session, now);

    let leaving = session.slide.as_ref().and_then(|slide| slide.leaving.as_deref());
    if let Some(panel) = session.panel.as_deref().or(leaving) {
        let hidden = session
            .slide
            .as_ref()
            .map_or(0, |slide| slide::hidden(slide, panel_width(list_area.width)));
        render_panel(frame, list_area, panel, hidden, history, now);
    }
}

#[cfg(test)]
mod tests;
