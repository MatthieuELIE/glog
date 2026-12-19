use std::time::Duration;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::{
    draw::{max_offset, panel_columns, panel_diff_rows, reveal_offset},
    history::History,
    panel::{Panel, fit_panel, receive, scroll, scroll_sideways},
    read::Shown,
    search::{Search, complete, next_after, previous_before, scan},
    slide::{self, Slide, start},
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

pub fn list_height(terminal_height: usize) -> usize {
    terminal_height.saturating_sub(1)
}

pub fn page(terminal_height: usize) -> usize {
    (list_height(terminal_height) / 2).max(1)
}

pub fn press(view: View, key: char, modifiers: KeyModifiers, len: usize, page: usize) -> View {
    let last = len.saturating_sub(1);

    if modifiers.contains(KeyModifiers::CONTROL) {
        if key == 'd' {
            return View {
                selected: (view.selected + page).min(last),
                ..view
            };
        }

        if key == 'u' {
            return View {
                selected: view.selected.saturating_sub(page),
                ..view
            };
        }

        return view;
    }

    if key == 'j' {
        return View {
            selected: (view.selected + 1).min(last),
            ..view
        };
    }

    if key == 'k' {
        return View {
            selected: view.selected.saturating_sub(1),
            ..view
        };
    }

    if key == 'g' {
        return View { selected: 0, ..view };
    }

    if key == 'G' {
        return View { selected: last, ..view };
    }

    if key == 'l' {
        return View {
            offset: view.offset + 1,
            ..view
        };
    }

    if key == 'h' {
        return View {
            offset: view.offset.saturating_sub(1),
            ..view
        };
    }

    view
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

pub fn fit_session(session: Session, history: &History, terminal_width: usize, terminal_height: usize) -> Session {
    let view = fit(
        session.view,
        history.len(),
        list_height(terminal_height),
        max_offset(history.max_lanes(), terminal_width),
    );
    let panel = session
        .panel
        .map(|panel| Box::new(fit_panel(*panel, panel_diff_rows(terminal_height), panel_columns(terminal_width))));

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

fn step(mut session: Session, key: KeyEvent, history: &History, terminal_width: usize, terminal_height: usize) -> Step {
    session.notice = None;

    if let Some(input) = session.input.take() {
        return type_in(session, input, key, history, terminal_width);
    }

    if matches!(key.code, KeyCode::Esc | KeyCode::Enter) && session.panel.is_some() {
        let slide = start(session.slide.take(), false, session.panel.take());

        return Step::Continue(
            Session {
                slide: Some(slide),
                ..session
            },
            vec![Effect::StopShow],
        );
    }

    if key.code == KeyCode::Esc {
        return Step::Continue(Session { search: None, ..session }, Vec::new());
    }

    if key.code == KeyCode::Enter {
        let hash = history.full_hash(session.view.selected);

        return Step::Continue(
            Session {
                panel: Some(Box::new(Panel::new(session.view.selected))),
                slide: Some(start(session.slide, true, None)),
                ..session
            },
            vec![Effect::Show(hash)],
        );
    }

    let KeyCode::Char(character) = key.code else {
        return Step::Continue(session, Vec::new());
    };

    if quits(character, key.modifiers) {
        return Step::Quit;
    }

    if character == '/' && !key.modifiers.contains(KeyModifiers::CONTROL) {
        return Step::Continue(
            Session {
                input: Some(String::new()),
                ..session
            },
            Vec::new(),
        );
    }

    if character == 'y' && !key.modifiers.contains(KeyModifiers::CONTROL) {
        let selected = session.view.selected;
        let notice = format!("copied {}", history.short_hash(selected));

        return Step::Continue(
            Session {
                notice: Some(notice),
                ..session
            },
            vec![Effect::Copy(history.full_hash(selected))],
        );
    }

    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    let scrolls = match (character, control) {
        ('j' | 'k', false) => Some((character == 'j', 1)),
        ('d' | 'u', true) => Some((character == 'd', page(terminal_height))),
        ('g' | 'G', false) => Some((character == 'G', usize::MAX)),
        _ => None,
    };

    if let Some((down, step)) = scrolls
        && let Some(panel) = session.panel.take()
    {
        let panel = Box::new(scroll(*panel, down, step, panel_diff_rows(terminal_height)));

        return Step::Continue(
            Session {
                panel: Some(panel),
                ..session
            },
            Vec::new(),
        );
    }

    if matches!(character, 'h' | 'l')
        && !control
        && let Some(panel) = session.panel.take()
    {
        let panel = Box::new(scroll_sideways(*panel, character == 'l', SIDEWAYS_STEP, panel_columns(terminal_width)));

        return Step::Continue(
            Session {
                panel: Some(panel),
                ..session
            },
            Vec::new(),
        );
    }

    let after = match_jump(&session, character, key.modifiers).map_or_else(
        || {
            press(
                session.view,
                list_key(character, session.panel.is_some(), control),
                key.modifiers,
                history.len(),
                page(terminal_height),
            )
        },
        |selected| View { selected, ..session.view },
    );

    Step::Continue(
        Session {
            view: settle(session.view, after, history, terminal_width),
            ..session
        },
        Vec::new(),
    )
}

#[cfg(test)]
mod tests;
