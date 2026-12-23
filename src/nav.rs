use std::time::Duration;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::{
    geometry::{list_height, max_offset, panel_columns, panel_diff_rows, panel_rows, reveal_offset},
    history::History,
    panel::{Panel, Shown, fit_panel, receive, scroll, scroll_sideways},
    search::{Search, complete, next_after, previous_before, scan},
    slide::{self, Slide, start},
    text::wrap_in_two,
};

const SIDEWAYS_STEP: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct View {
    pub selected: usize,
    pub top: usize,
    pub offset: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub view: View,
    pub input: Option<String>,
    pub search: Option<Search>,
    pub notice: Option<String>,
    pub panel: Option<Box<Panel>>,
    pub slide: Option<Slide>,
}

/// What a key asks the event loop to do outside the session.
#[derive(Debug, PartialEq)]
pub enum Effect {
    /// Put this text in the terminal's clipboard.
    Copy(String),
    /// Start reading `git show` of the commit with this full hash.
    Show(String),
    /// Stop reading `git show`.
    StopShow,
}

#[derive(Debug, PartialEq)]
pub enum Step {
    Continue(Session, Vec<Effect>),
    Quit,
}

pub enum Loading {
    Reading,
    Done,
    Failed(String),
}

pub fn draws_without_key(loading: &Loading, reading_show: bool, sliding: bool) -> bool {
    reading_show || sliding || matches!(loading, Loading::Reading)
}

pub fn page(terminal_height: usize) -> usize {
    half_page(list_height(terminal_height))
}

fn select(view: View, selected: usize) -> View {
    View { selected, ..view }
}

fn shift(view: View, offset: usize) -> View {
    View { offset, ..view }
}

pub fn press(view: View, key: char, modifiers: KeyModifiers, len: usize, page: usize) -> View {
    let last = len.saturating_sub(1);

    match (key, modifiers.contains(KeyModifiers::CONTROL)) {
        ('d', true) => select(view, (view.selected + page).min(last)),
        ('u', true) => select(view, view.selected.saturating_sub(page)),
        ('j', false) => select(view, (view.selected + 1).min(last)),
        ('k', false) => select(view, view.selected.saturating_sub(1)),
        ('g', false) => select(view, 0),
        ('G', false) => select(view, last),
        ('l', false) => shift(view, view.offset + 1),
        ('h', false) => shift(view, view.offset.saturating_sub(1)),
        _ => view,
    }
}

pub fn fit(view: View, len: usize, height: usize, max_offset: usize) -> View {
    let selected = view.selected.min(len.saturating_sub(1));
    let top = view.top.min(selected).max((selected + 1).saturating_sub(height));

    View {
        selected,
        top,
        offset: view.offset.min(max_offset),
    }
}

/// The rows of the diff under the header of the commit the panel shows.
fn diff_rows(panel: &Panel, history: &History, terminal_width: usize, terminal_height: usize) -> usize {
    let subject_rows = wrap_in_two(history.subject(panel.row), panel_columns(terminal_width)).len();

    panel_diff_rows(terminal_height, subject_rows)
}

pub fn fit_session(session: Session, history: &History, terminal_width: usize, terminal_height: usize) -> Session {
    let view = fit(
        session.view,
        history.len(),
        list_height(terminal_height),
        max_offset(history.max_lanes(), terminal_width),
    );
    let panel = session.panel.map(|panel| {
        let rows = diff_rows(&panel, history, terminal_width, terminal_height);

        Box::new(fit_panel(*panel, rows, panel_columns(terminal_width)))
    });

    Session { view, panel, ..session }
}

pub fn follow(before: View, after: View, node_offset: usize) -> View {
    if after.selected == before.selected {
        return after;
    }

    View {
        offset: node_offset,
        ..after
    }
}

pub fn quits(key: char, modifiers: KeyModifiers) -> bool {
    key == 'q' || (key == 'c' && modifiers.contains(KeyModifiers::CONTROL))
}

fn settle(before: View, after: View, history: &History, terminal_width: usize) -> View {
    let node_column = history.lane_row(after.selected).node_column as usize;
    let node_offset = reveal_offset(after.offset, node_column, history.max_lanes(), terminal_width);

    follow(before, after, node_offset)
}

fn submit(session: Session, input: String, history: &History, terminal_width: usize) -> Session {
    if input.is_empty() {
        return Session {
            input: Some(input),
            ..session
        };
    }

    let found = scan(history, &input);
    let selected = next_after(&found.matches, session.view.selected).unwrap_or(session.view.selected);
    let after = View { selected, ..session.view };

    Session {
        view: settle(session.view, after, history, terminal_width),
        search: Some(found),
        ..session
    }
}

fn match_jump(session: &Session, key: char, modifiers: KeyModifiers) -> Option<usize> {
    let search = session.search.as_ref()?;

    if modifiers.contains(KeyModifiers::CONTROL) {
        return None;
    }

    if key == 'n' {
        return next_after(&search.matches, session.view.selected);
    }

    if key == 'N' {
        return previous_before(&search.matches, session.view.selected);
    }

    None
}

fn edit(input: String, key: KeyEvent) -> Option<String> {
    if key.code == KeyCode::Esc {
        return None;
    }

    if key.code == KeyCode::Backspace {
        let mut kept = input.chars();

        return kept.next_back().map(|_| kept.collect());
    }

    match key.code {
        KeyCode::Char(character) if !key.modifiers.contains(KeyModifiers::CONTROL) => Some(format!("{input}{character}")),
        _ => Some(input),
    }
}

fn type_in(session: Session, input: String, key: KeyEvent, history: &History, terminal_width: usize) -> Step {
    if key.code == KeyCode::Enter {
        return Step::Continue(submit(session, input, history, terminal_width), Vec::new());
    }

    if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
        return Step::Quit;
    }

    Step::Continue(
        Session {
            input: edit(input, key),
            ..session
        },
        Vec::new(),
    )
}

pub fn complete_search(session: Session, history: &History) -> Session {
    Session {
        search: session.search.map(|search| complete(search, history)),
        ..session
    }
}

pub fn receive_show(session: Session, event: Shown) -> Session {
    Session {
        panel: session.panel.map(|panel| Box::new(receive(*panel, event))),
        ..session
    }
}

/// Moves the sliding panel on by the time since the last frame.
pub fn tick(session: Session, time: Duration) -> Session {
    Session {
        slide: session.slide.and_then(|slide| slide::advance(slide, time)),
        ..session
    }
}

fn list_key(character: char, panel_open: bool, control: bool) -> char {
    if !panel_open || control {
        return character;
    }

    match character {
        'J' => 'j',
        'K' => 'k',
        _ => character,
    }
}

fn follow_panel(session: Session, history: &History, mut effects: Vec<Effect>) -> Step {
    let selected = session.view.selected;

    if session.panel.as_ref().is_none_or(|panel| panel.row == selected) {
        return Step::Continue(session, effects);
    }

    effects.push(Effect::StopShow);
    effects.push(Effect::Show(history.full_hash(selected)));

    Step::Continue(
        Session {
            panel: Some(Box::new(Panel::new(selected))),
            ..session
        },
        effects,
    )
}

pub fn advance(session: Session, key: KeyEvent, history: &History, terminal_width: usize, terminal_height: usize) -> Step {
    match step(session, key, history, terminal_width, terminal_height) {
        Step::Continue(session, effects) => follow_panel(session, history, effects),
        Step::Quit => Step::Quit,
    }
}

fn stay(session: Session) -> Step {
    Step::Continue(session, Vec::new())
}

fn close_panel(mut session: Session) -> Step {
    let slide = start(session.slide.take(), session.panel.take());

    Step::Continue(
        Session {
            slide: Some(slide),
            ..session
        },
        vec![Effect::StopShow],
    )
}

fn open_panel(session: Session, history: &History) -> Step {
    let hash = history.full_hash(session.view.selected);

    Step::Continue(
        Session {
            panel: Some(Box::new(Panel::new(session.view.selected))),
            slide: Some(start(session.slide, None)),
            ..session
        },
        vec![Effect::Show(hash)],
    )
}

fn clear_search(session: Session) -> Step {
    stay(Session { search: None, ..session })
}

fn open_input(session: Session) -> Step {
    stay(Session {
        input: Some(String::new()),
        ..session
    })
}

fn copy_hash(session: Session, history: &History) -> Step {
    let selected = session.view.selected;
    let notice = format!("copied {}", history.short_hash(selected));

    Step::Continue(
        Session {
            notice: Some(notice),
            ..session
        },
        vec![Effect::Copy(history.full_hash(selected))],
    )
}

fn scrolls_panel(character: char, control: bool) -> bool {
    matches!((character, control), ('j' | 'k' | 'g' | 'G' | 'h' | 'l', false) | ('d' | 'u', true))
}

fn half_page(rows: usize) -> usize {
    (rows / 2).max(1)
}

/// Half the panel, short of the diff's height so that no line passes unseen under the stuck banner.
fn panel_half_page(terminal_height: usize, diff_height: usize) -> usize {
    half_page(panel_rows(terminal_height)).min(diff_height.saturating_sub(1)).max(1)
}

fn scroll_panel(panel: Panel, character: char, control: bool, history: &History, terminal_width: usize, terminal_height: usize) -> Panel {
    let rows = diff_rows(&panel, history, terminal_width, terminal_height);
    let columns = panel_columns(terminal_width);

    match (character, control) {
        ('j' | 'k', false) => scroll(panel, character == 'j', 1, rows, columns),
        ('d' | 'u', true) => scroll(panel, character == 'd', panel_half_page(terminal_height, rows), rows, columns),
        ('g' | 'G', false) => scroll(panel, character == 'G', usize::MAX, rows, columns),
        ('h' | 'l', false) => scroll_sideways(panel, character == 'l', SIDEWAYS_STEP, columns),
        _ => panel,
    }
}

fn move_view(session: Session, character: char, modifiers: KeyModifiers, history: &History, terminal_width: usize, terminal_height: usize) -> Step {
    let control = modifiers.contains(KeyModifiers::CONTROL);
    let after = match_jump(&session, character, modifiers).map_or_else(
        || {
            press(
                session.view,
                list_key(character, session.panel.is_some(), control),
                modifiers,
                history.len(),
                page(terminal_height),
            )
        },
        |selected| View { selected, ..session.view },
    );

    stay(Session {
        view: settle(session.view, after, history, terminal_width),
        ..session
    })
}

fn press_character(
    mut session: Session,
    character: char,
    modifiers: KeyModifiers,
    history: &History,
    terminal_width: usize,
    terminal_height: usize,
) -> Step {
    let control = modifiers.contains(KeyModifiers::CONTROL);

    if quits(character, modifiers) {
        return Step::Quit;
    }

    if character == '/' && !control {
        return open_input(session);
    }

    if character == 'y' && !control {
        return copy_hash(session, history);
    }

    if scrolls_panel(character, control)
        && let Some(panel) = session.panel.take()
    {
        let panel = Box::new(scroll_panel(*panel, character, control, history, terminal_width, terminal_height));

        return stay(Session {
            panel: Some(panel),
            ..session
        });
    }

    move_view(session, character, modifiers, history, terminal_width, terminal_height)
}

fn step(mut session: Session, key: KeyEvent, history: &History, terminal_width: usize, terminal_height: usize) -> Step {
    session.notice = None;

    if let Some(input) = session.input.take() {
        return type_in(session, input, key, history, terminal_width);
    }

    if matches!(key.code, KeyCode::Esc | KeyCode::Enter) && session.panel.is_some() {
        return close_panel(session);
    }

    match key.code {
        KeyCode::Esc => clear_search(session),
        KeyCode::Enter => open_panel(session, history),
        KeyCode::Char(character) => press_character(session, character, key.modifiers, history, terminal_width, terminal_height),
        _ => stay(session),
    }
}

#[cfg(test)]
mod tests;
