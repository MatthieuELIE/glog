use std::ops::Range;

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Clear, List, ListItem, Paragraph},
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::{
    date::relative,
    history::{History, SHORT_HASH_WIDTH},
    lanes::{Cell, advance, cells},
    nav::{Loading, Session, list_height},
    panel::{Kind, Panel, from_column},
    parse::{Ref, RefKind},
    read::Identity,
    search::{Search, find, find_in_hash},
    slide,
    theme::{BASE, BLUE, GREEN, LANE_COLORS, MANTLE, OVERLAY, RED, SUBTEXT, SURFACE0, SURFACE1, TEXT, YELLOW},
};

const DATE_WIDTH: usize = 4;
const AUTHOR_WIDTH: usize = 15;
const SEPARATORS_WIDTH: usize = 4;
const CELLS_PER_LANE: usize = 2;
const ELLIPSIS: char = '…';
const STATUS_SEPARATOR: &str = "  ";
const STATUS_MARGIN: &str = " ";
const NO_MATCH: &str = "no match";
const EDGE_CELLS: usize = 2;
const MIN_DIMMED_WINDOW: usize = 5;
const PANEL_PERCENT: usize = 60;
const FULL_PANEL_BELOW: u16 = 100;

fn pad(text: &str, width: usize) -> String {
    let padding = width.saturating_sub(text.width());

    format!("{text}{}", " ".repeat(padding))
}

fn truncate(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_string();
    }

    let mut kept = String::new();
    let mut kept_width = 0;
    for character in text.chars() {
        let character_width = character.width().unwrap_or(0);
        if kept_width + character_width >= width {
            break;
        }
        kept.push(character);
        kept_width += character_width;
    }

    if width > 0 {
        kept.push(ELLIPSIS);
    }

    kept
}

fn graph_width(max_lanes: usize) -> usize {
    (CELLS_PER_LANE * max_lanes).saturating_sub(1)
}

fn window_width(graph_width: usize, terminal_width: usize) -> usize {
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

fn dim<'a>(spans: impl Iterator<Item = &'a mut Span<'static>>) {
    for span in spans {
        span.style = Style::new().fg(SURFACE1);
    }
}

fn lane_color(color: u32) -> Color {
    LANE_COLORS[color as usize % LANE_COLORS.len()]
}

fn graph_spans(cells: &[Cell], offset: usize, graph_width: usize, window_width: usize) -> Vec<Span<'static>> {
    let start = offset * CELLS_PER_LANE;
    let mut spans: Vec<Span<'static>> = cells
        .iter()
        .map(|cell| Span::styled(cell.symbol.to_string(), Style::new().fg(lane_color(cell.color))))
        .collect();
    if window_width >= MIN_DIMMED_WINDOW {
        if offset > 0 {
            dim(spans.iter_mut().take(EDGE_CELLS));
        }

        if start + window_width < graph_width {
            dim(spans.iter_mut().rev().take(EDGE_CELLS));
        }
    }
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

fn thousands(number: usize) -> String {
    let digits = number.to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }

    grouped
}

fn repo_width(identity: &Identity) -> usize {
    if identity.name.is_empty() {
        return 0;
    }

    identity.name.width() + STATUS_SEPARATOR.width()
}

fn branch_width(identity: &Identity) -> usize {
    if identity.branch.is_empty() {
        return 0;
    }

    pill_label(&identity.branch).width() + STATUS_SEPARATOR.width()
}

fn filter_width(identity: &Identity) -> usize {
    if identity.filter.is_empty() {
        return 0;
    }

    identity.filter.width() + STATUS_SEPARATOR.width()
}

fn pill_label(name: &str) -> String {
    format!(" {name} ")
}

fn shown_parts(identity: &Identity, tail_width: usize, width: usize) -> (bool, bool, bool) {
    let branch = branch_width(identity);
    let filter = filter_width(identity);
    if repo_width(identity) + filter + branch + tail_width <= width {
        return (true, true, true);
    }
    if filter + branch + tail_width <= width {
        return (false, true, true);
    }

    (false, false, branch + tail_width <= width)
}

fn identity_spans(identity: &Identity, width: usize, tail_width: usize) -> Vec<Span<'static>> {
    let (show_repo, show_filter, show_branch) = shown_parts(identity, tail_width, width);
    let mut spans = Vec::new();
    if show_repo && repo_width(identity) > 0 {
        spans.push(Span::styled(identity.name.clone(), Style::new().fg(SUBTEXT)));
        spans.push(Span::raw(STATUS_SEPARATOR));
    }
    if show_filter && filter_width(identity) > 0 {
        spans.push(Span::styled(identity.filter.clone(), Style::new().fg(SUBTEXT)));
        spans.push(Span::raw(STATUS_SEPARATOR));
    }
    if show_branch && branch_width(identity) > 0 {
        let pill = Style::new().fg(BASE).bg(TEXT).add_modifier(Modifier::BOLD);
        spans.push(Span::styled(pill_label(&identity.branch), pill));
        spans.push(Span::raw(STATUS_SEPARATOR));
    }

    spans
}

fn status_line(identity: &Identity, rank: usize, total: usize, loading: &Loading, width: usize, reserved: usize) -> Line<'static> {
    let mut position = format!("{}/{}", thousands(rank), thousands(total));
    if matches!(loading, Loading::Reading) {
        position.push(ELLIPSIS);
    }
    let mut spans = identity_spans(identity, width, position.width() + STATUS_MARGIN.width() + reserved);
    spans.push(Span::styled(position, Style::new().fg(OVERLAY)));
    spans.push(Span::raw(STATUS_MARGIN));

    Line::from(spans).right_aligned()
}

struct Left {
    text: String,
    color: Color,
    counter: Option<(String, Color)>,
    reserves_room: bool,
}

fn counter(search: &Search, selected: usize) -> (String, Color) {
    if search.matches.is_empty() {
        return (NO_MATCH.to_string(), RED);
    }

    let total = thousands(search.matches.len());
    match search.matches.binary_search(&selected) {
        Ok(index) => (format!("{}/{total}", thousands(index + 1)), OVERLAY),
        Err(_) => (total, OVERLAY),
    }
}

fn left_of(session: &Session, loading: &Loading) -> Option<Left> {
    if let Some(notice) = &session.notice {
        return Some(Left {
            text: notice.clone(),
            color: OVERLAY,
            counter: None,
            reserves_room: true,
        });
    }

    if let Some(input) = &session.input {
        return Some(Left {
            text: format!("/{input}"),
            color: TEXT,
            counter: None,
            reserves_room: true,
        });
    }

    if let Loading::Failed(message) = loading {
        return Some(Left {
            text: message.lines().next().unwrap_or_default().to_string(),
            color: RED,
            counter: None,
            reserves_room: false,
        });
    }

    let search = session.search.as_ref()?;

    Some(Left {
        text: format!("/{}", search.query),
        color: TEXT,
        counter: Some(counter(search, session.view.selected)),
        reserves_room: true,
    })
}

fn counter_width(left: &Left) -> usize {
    left.counter.as_ref().map_or(0, |(counter, _)| STATUS_SEPARATOR.width() + counter.width())
}

fn left_line(left: &Left, room: usize) -> Line<'static> {
    let text = truncate(&left.text, room.saturating_sub(counter_width(left)));
    let mut spans = vec![Span::styled(text, Style::new().fg(left.color))];
    if let Some((counter, color)) = &left.counter {
        spans.push(Span::raw(STATUS_SEPARATOR));
        spans.push(Span::styled(counter.clone(), Style::new().fg(*color)));
    }

    Line::from(spans)
}

fn panel_width(width: u16) -> u16 {
    if width < FULL_PANEL_BELOW {
        return width;
    }

    u16::try_from(usize::from(width) * PANEL_PERCENT / 100).unwrap_or(width)
}

pub fn panel_columns(terminal_width: usize) -> usize {
    usize::from(panel_width(u16::try_from(terminal_width).unwrap_or(u16::MAX)))
}

/// The rows the header and the blank line under it take at the top of the panel.
const HEADER_ROWS: usize = 5;

/// The rows of the diff the panel shows in a terminal `terminal_height` rows high.
pub fn panel_diff_rows(terminal_height: usize) -> usize {
    list_height(terminal_height).saturating_sub(HEADER_ROWS)
}

fn header_lines(history: &History, row: usize, now: i64) -> Vec<Line<'static>> {
    vec![
        Line::styled(history.full_hash(row), Style::new().fg(OVERLAY)),
        Line::from(vec![
            Span::styled(history.author(row).to_string(), Style::new().fg(SUBTEXT)),
            Span::raw(STATUS_SEPARATOR),
            Span::styled(relative(now, history.time(row)), Style::new().fg(OVERLAY)),
        ]),
        Line::default(),
        Line::styled(history.subject(row).to_string(), subject_style(true)),
    ]
}

fn diff_style(kind: Kind) -> Style {
    match kind {
        Kind::Add => Style::new().fg(GREEN),
        Kind::Remove | Kind::Failure => Style::new().fg(RED),
        Kind::Hunk => Style::new().fg(BLUE),
        Kind::File => Style::new().fg(TEXT).add_modifier(Modifier::BOLD),
        Kind::Context => Style::new().fg(SUBTEXT),
    }
}

fn render_panel(frame: &mut Frame, list_area: Rect, panel: &Panel, hidden: u16, history: &History, now: i64) {
    let [_, full] = Layout::horizontal([Constraint::Fill(1), Constraint::Length(panel_width(list_area.width))]).areas(list_area);
    let area = Rect {
        x: full.x + hidden,
        width: full.width - hidden,
        ..full
    };
    let mut lines = header_lines(history, panel.row, now);
    lines.push(Line::default());
    lines.extend(
        panel
            .lines
            .iter()
            .skip(panel.scroll)
            .map(|line| Line::styled(from_column(&line.text, panel.sideways), diff_style(line.kind))),
    );

    frame.render_widget(Clear, area);
    frame.render_widget(Paragraph::new(lines).style(Style::new().bg(MANTLE)), area);
}

pub fn render(frame: &mut Frame, history: &History, session: &Session, loading: &Loading, identity: &Identity, now: i64) {
    let view = session.view;
    let full = frame.area();
    let [list_area, status_area] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(full);
    let rank = (view.selected + 1).min(history.len());
    let left = left_of(session, loading);
    let reserved = left
        .as_ref()
        .filter(|left| left.reserves_room)
        .map_or(0, |left| left.text.width() + counter_width(left) + STATUS_SEPARATOR.width());
    let status = status_line(identity, rank, history.len(), loading, usize::from(full.width), reserved);
    if let Some(left) = &left {
        let room = usize::from(full.width).saturating_sub(status.width() + STATUS_SEPARATOR.width());
        let line = left_line(left, room);
        if session.input.is_some() {
            frame.set_cursor_position((status_area.x + u16::try_from(line.width()).unwrap_or(u16::MAX), status_area.y));
        }
        frame.render_widget(Paragraph::new(line), status_area);
    }
    frame.render_widget(Paragraph::new(status), status_area);

    let graph_width = graph_width(history.max_lanes());
    let terminal_width = usize::from(full.width);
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
