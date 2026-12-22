use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    history::{History, Identity},
    nav::{Loading, Session},
    search::Search,
    text::{ELLIPSIS, STATUS_SEPARATOR, truncate},
    theme::{BASE, OVERLAY, RED, SUBTEXT, TEXT},
};

const STATUS_MARGIN: &str = " ";
const NO_MATCH: &str = "no match";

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

fn pill_label(name: &str) -> String {
    format!(" {name} ")
}

#[derive(Debug, Default)]
pub struct StatusContext {
    pub identity: Identity,
    pub filter: String,
}

fn identity_spans(context: &StatusContext, width: usize, tail_width: usize) -> Vec<Span<'static>> {
    let plain = Style::new().fg(SUBTEXT);
    let pill = Style::new().fg(BASE).bg(TEXT).add_modifier(Modifier::BOLD);
    let mut parts = vec![
        Span::styled(context.identity.name.clone(), plain),
        Span::styled(context.filter.clone(), plain),
        Span::styled(pill_label(&context.identity.branch), pill),
    ];
    parts.retain(|part| !part.content.trim().is_empty());
    while !parts.is_empty() && parts.iter().map(|part| part.width() + STATUS_SEPARATOR.width()).sum::<usize>() + tail_width > width {
        parts.remove(0);
    }

    parts.into_iter().flat_map(|part| [part, Span::raw(STATUS_SEPARATOR)]).collect()
}

fn status_line(context: &StatusContext, rank: usize, total: usize, loading: &Loading, width: usize, reserved: usize) -> Line<'static> {
    let mut position = format!("{}/{}", thousands(rank), thousands(total));
    if matches!(loading, Loading::Reading) {
        position.push(ELLIPSIS);
    }
    let mut spans = identity_spans(context, width, position.width() + STATUS_MARGIN.width() + reserved);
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

pub fn render_status(frame: &mut Frame, status_area: Rect, history: &History, session: &Session, loading: &Loading, context: &StatusContext) {
    let rank = (session.view.selected + 1).min(history.len());
    let left = left_of(session, loading);
    let reserved = left
        .as_ref()
        .filter(|left| left.reserves_room)
        .map_or(0, |left| left.text.width() + counter_width(left) + STATUS_SEPARATOR.width());
    let status = status_line(context, rank, history.len(), loading, usize::from(status_area.width), reserved);
    if let Some(left) = &left {
        let room = usize::from(status_area.width).saturating_sub(status.width() + STATUS_SEPARATOR.width());
        let line = left_line(left, room);
        if session.input.is_some() {
            frame.set_cursor_position((status_area.x + u16::try_from(line.width()).unwrap_or(u16::MAX), status_area.y));
        }
        frame.render_widget(Paragraph::new(line), status_area);
    }
    frame.render_widget(Paragraph::new(status), status_area);
}
