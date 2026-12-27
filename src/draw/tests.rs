use std::time::Duration;

use ratatui::{
    Terminal,
    backend::TestBackend,
    buffer::Buffer,
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    style::Color,
};

use crate::{
    draw::render,
    history::History,
    nav::{Effect, Loading, Session, Step, advance, complete_search, fit_session, receive_show, tick},
    panel::Shown,
    parse::parse,
    status::StatusContext,
};

mod list;
mod panel;
mod status;

const SEP: &str = "\x1f";
const NOW: i64 = 2_000_000;

fn line(hash: &str, parents: &str, refs: &str, date: &str, author: &str, subject: &str) -> String {
    [hash, parents, refs, date, author, subject].join(SEP)
}

fn draw(log: &str, width: u16, height: u16) -> Buffer {
    draw_after(log, width, height, "")
}

fn draw_after(log: &str, width: u16, height: u16, keys: &str) -> Buffer {
    let keys: Vec<(char, KeyModifiers)> = keys.chars().map(|key| (key, KeyModifiers::NONE)).collect();

    draw_chords(log, width, height, &keys)
}

fn draw_chords(log: &str, width: u16, height: u16, keys: &[(char, KeyModifiers)]) -> Buffer {
    draw_loading_chords(log, width, height, keys, &Loading::Done)
}

fn draw_loading(log: &str, width: u16, height: u16, keys: &str, loading: &Loading) -> Buffer {
    let keys: Vec<(char, KeyModifiers)> = keys.chars().map(|key| (key, KeyModifiers::NONE)).collect();

    draw_loading_chords(log, width, height, &keys, loading)
}

fn draw_loading_chords(log: &str, width: u16, height: u16, keys: &[(char, KeyModifiers)], loading: &Loading) -> Buffer {
    draw_identified(log, width, height, keys, loading, &StatusContext::default())
}

fn draw_identified(log: &str, width: u16, height: u16, keys: &[(char, KeyModifiers)], loading: &Loading, identity: &StatusContext) -> Buffer {
    let inputs: Vec<Input> = keys
        .iter()
        .map(|&(key, modifiers)| Input::Key(KeyEvent::new(KeyCode::Char(key), modifiers)))
        .collect();

    draw_inputs_identified(log, width, height, &inputs, loading, identity)
}

#[derive(Clone)]
enum Input {
    Key(KeyEvent),
    Commits(String),
    Show(Shown),
    Elapsed(Duration),
    Resize(u16, u16),
}

const SLIDE: Duration = Duration::from_millis(1000);

fn draw_inputs(log: &str, width: u16, height: u16, inputs: &[Input]) -> Buffer {
    draw_inputs_identified(log, width, height, inputs, &Loading::Done, &StatusContext::default())
}

fn draw_inputs_identified(log: &str, width: u16, height: u16, inputs: &[Input], loading: &Loading, identity: &StatusContext) -> Buffer {
    replay(log, width, height, inputs, loading, identity).0.backend().buffer().clone()
}

fn effects_after(log: &str, inputs: &[Input]) -> Vec<Effect> {
    replay(log, 60, 5, inputs, &Loading::Done, &StatusContext::default()).1
}

fn advance_key(session: Session, key: KeyEvent, history: &History, size: (u16, u16), effects: &mut Vec<Effect>) -> Session {
    let (width, height) = size;
    let Step::Continue(next, requested) = advance(session.clone(), key, history, usize::from(width), usize::from(height) + 1) else {
        return session;
    };
    effects.extend(requested);

    next
}

fn apply(
    input: &Input,
    session: Session,
    history: &mut History,
    terminal: &mut Terminal<TestBackend>,
    size: &mut (u16, u16),
    effects: &mut Vec<Effect>,
) -> Session {
    match input {
        Input::Key(key) => advance_key(session, *key, history, *size, effects),
        Input::Resize(width, height) => {
            *size = (*width, *height);
            terminal.backend_mut().resize(*width, height + 1);

            session
        }
        Input::Commits(batch) => {
            parse(batch).into_iter().for_each(|commit| history.push(commit));

            complete_search(session, history)
        }
        Input::Show(event) => receive_show(session, event.clone()),
        Input::Elapsed(time) => tick(session, *time),
    }
}

fn replay(log: &str, width: u16, height: u16, inputs: &[Input], loading: &Loading, identity: &StatusContext) -> (Terminal<TestBackend>, Vec<Effect>) {
    let mut history = History::default();
    parse(log).into_iter().for_each(|commit| history.push(commit));
    let mut terminal = Terminal::new(TestBackend::new(width, height + 1)).unwrap();
    let mut session = Session::default();
    let mut effects = Vec::new();
    let mut size = (width, height);
    let frame_after = |terminal: &mut Terminal<TestBackend>, session: Session, history: &History, (width, height): (u16, u16)| {
        let session = fit_session(session, history, usize::from(width), usize::from(height) + 1);
        terminal.draw(|frame| render(frame, history, &session, loading, identity, NOW)).unwrap();

        session
    };

    session = frame_after(&mut terminal, session, &history, size);
    for input in inputs {
        session = apply(input, session, &mut history, &mut terminal, &mut size, &mut effects);
        session = frame_after(&mut terminal, session, &history, size);
    }

    if !matches!(inputs.last(), Some(Input::Elapsed(_))) {
        frame_after(&mut terminal, tick(session, SLIDE), &history, size);
    }

    (terminal, effects)
}

fn row_text(buffer: &Buffer, y: u16) -> String {
    (0..buffer.area.width).map(|x| buffer[(x, y)].symbol().to_string()).collect()
}

const SURFACE0: Color = Color::Rgb(0x31, 0x32, 0x44);
const SURFACE1: Color = Color::Rgb(0x45, 0x47, 0x5a);

fn five_commits() -> String {
    ["e", "d", "c", "b", "a"]
        .map(|name| line(&name.repeat(8), "", "", "1913600", "Ann", &format!("commit {name}")))
        .join("\n")
}

fn highlighted_rows(buffer: &Buffer) -> Vec<u16> {
    (0..buffer.area.height).filter(|&y| buffer[(0, y)].bg == SURFACE0).collect()
}

const CTRL: KeyModifiers = KeyModifiers::CONTROL;

const BLUE: Color = Color::Rgb(0x89, 0xb4, 0xfa);
const GREEN: Color = Color::Rgb(0xa6, 0xe3, 0xa1);
const RED: Color = Color::Rgb(0xf3, 0x8b, 0xa8);

const BASE: Color = Color::Rgb(0x1e, 0x1e, 0x2e);
const TEXT: Color = Color::Rgb(0xcd, 0xd6, 0xf4);
const SUBTEXT: Color = Color::Rgb(0xa6, 0xad, 0xc8);

fn column_of(buffer: &Buffer, y: u16, text: &str) -> u16 {
    let row = row_text(buffer, y);
    let x = row.find(text).unwrap_or_else(|| panic!("{text} not in {row}"));

    row[..x].chars().count() as u16
}

fn cell_at<'a>(buffer: &'a Buffer, y: u16, text: &str) -> &'a ratatui::buffer::Cell {
    &buffer[(column_of(buffer, y, text), y)]
}

fn three_commits() -> String {
    [
        line("ccccccc", "bbbbbbb", "", "1913600", "Ann", "third"),
        line("bbbbbbb", "aaaaaaa", "", "1913600", "Ann", "second"),
        line("aaaaaaa", "", "", "1913600", "Ann", "first"),
    ]
    .join("\n")
}

const OVERLAY_COLOR: Color = Color::Rgb(0x6c, 0x70, 0x86);

fn last_row(buffer: &Buffer) -> String {
    row_text(buffer, buffer.area.height - 1)
}

fn press_key(code: KeyCode) -> Input {
    Input::Key(KeyEvent::new(code, KeyModifiers::NONE))
}

fn typed(text: &str) -> Vec<Input> {
    text.chars().map(|character| press_key(KeyCode::Char(character))).collect()
}

fn searching(query: &str) -> Vec<Input> {
    [typed("/"), typed(query), vec![press_key(KeyCode::Enter)]].concat()
}

fn searched(log: &str, height: u16, query: &str) -> Buffer {
    draw_inputs(log, 60, height, &searching(query))
}

fn commit(hash: &str, refs: &str, author: &str, subject: &str) -> String {
    line(hash, "", refs, "1913600", author, subject)
}

fn author_of(row: usize) -> &'static str {
    if row % 2 == 1 {
        return "Bob";
    }

    "Ann"
}

fn bob_on_rows_one_and_three() -> String {
    ["e", "d", "c", "b", "a"]
        .iter()
        .enumerate()
        .map(|(row, name)| commit(&name.repeat(8), "", author_of(row), &format!("commit {name}")))
        .collect::<Vec<_>>()
        .join("\n")
}

fn bob_search() -> Vec<Input> {
    searching("Bob")
}

fn arrived_bob() -> String {
    commit("9999999", "", "Bob", "arrived late")
}

fn full_hash(last_character: char) -> String {
    format!("abcdef0{}", last_character.to_string().repeat(33))
}

fn twins_log() -> String {
    [
        commit(&full_hash('1'), "", "Ann", "first twin"),
        commit(&full_hash('2'), "", "Ann", "second twin"),
    ]
    .join("\n")
}

fn opened(keys: &str) -> Vec<Input> {
    [typed(keys), vec![press_key(KeyCode::Enter)]].concat()
}

fn ctrl(key: char, times: usize) -> Vec<Input> {
    vec![Input::Key(KeyEvent::new(KeyCode::Char(key), CTRL)); times]
}
