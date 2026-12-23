use std::time::Duration;

use ratatui::{
    Terminal,
    backend::{Backend, TestBackend},
    buffer::Buffer,
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    style::{Color, Modifier},
};
use unicode_width::UnicodeWidthStr;

use crate::{
    draw::render,
    geometry::{max_offset, panel_diff_rows, reveal_offset},
    history::{History, Identity},
    nav::{Effect, Loading, Session, Step, View, advance, complete_search, fit, fit_session, press, receive_show, tick},
    panel::Shown,
    parse::parse,
    status::StatusContext,
};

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

fn cursor_after(log: &str, width: u16, height: u16, inputs: &[Input]) -> Option<(u16, u16)> {
    let (mut terminal, _) = replay(log, width, height, inputs, &Loading::Done, &StatusContext::default());

    terminal.backend_mut().get_cursor_position().ok().map(|position| (position.x, position.y))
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

#[test]
fn shows_one_row_per_commit_newest_first() {
    let log = [
        line("bbbbbbbb", "aaaaaaaa", "", "1913600", "Ann", "second"),
        line("aaaaaaaa", "", "", "1827200", "Ann", "first"),
    ]
    .join("\n");

    let buffer = draw(&log, 60, 3);

    assert!(row_text(&buffer, 0).contains("second"));
    assert!(row_text(&buffer, 1).contains("first"));
    assert_eq!(row_text(&buffer, 2).trim(), "");
}

fn two_commits() -> String {
    [
        line("1234567890abcdef", "fedcba0987654321", "", "1740800", "Ann", "short subject"),
        line("fedcba0987654321", "", "", "790400", "Bartholomew", "older"),
    ]
    .join("\n")
}

#[test]
fn aligns_graph_hash_date_author_and_message_columns() {
    let buffer = draw(&two_commits(), 60, 2);

    assert_eq!(row_text(&buffer, 0).trim_end(), "● 1234567 3d   Ann             short subject");
    assert_eq!(row_text(&buffer, 1).trim_end(), "● fedcba0 14d  Bartholomew     older");
}

#[test]
fn truncates_an_author_wider_than_fifteen_cells_with_an_ellipsis() {
    let log = line("1234567890abcdef", "", "", "1913600", "Bartholomew Maximilian Fitzgerald", "subject");

    let buffer = draw(&log, 60, 1);

    assert_eq!(row_text(&buffer, 0).trim_end(), "● 1234567 1d   Bartholomew Ma… subject");
}

#[test]
fn shows_the_date_on_four_cells_whatever_the_loaded_commits() {
    let log = line("1234567890abcdef", "", "", "1999990", "Ann", "short subject");

    let buffer = draw(&log, 60, 1);

    assert_eq!(row_text(&buffer, 0).trim_end(), "● 1234567 now  Ann             short subject");
}

#[test]
fn draws_head_as_a_hollow_node_and_other_commits_as_filled_nodes() {
    let log = [
        line("bbbbbbbb", "aaaaaaaa", "origin/main", "1913600", "Ann", "second"),
        line("aaaaaaaa", "", "HEAD -> main, tag: v1", "1827200", "Ann", "first"),
        line("cccccccc", "", "HEAD", "1740800", "Ann", "detached"),
    ]
    .join("\n");

    let buffer = draw(&log, 40, 3);

    assert!(row_text(&buffer, 0).starts_with('●'));
    assert!(row_text(&buffer, 1).starts_with('○'));
    assert!(row_text(&buffer, 2).starts_with('○'));
}

#[test]
fn aligns_columns_by_display_width_for_wide_characters() {
    let log = [
        line("1234567890abcdef", "", "", "1740800", "山田", "Wide"),
        line("fedcba0987654321", "", "", "1740800", "Ann", "Narrow"),
    ]
    .join("\n");

    let buffer = draw(&log, 40, 2);

    let column_of = |y: u16, symbol: &str| (0..40).find(|&x| buffer[(x, y)].symbol() == symbol);

    assert_eq!(column_of(0, "W"), column_of(1, "N"));
    assert!(column_of(0, "W").is_some());
}

#[test]
fn truncates_the_message_first_in_a_narrow_terminal() {
    let buffer = draw(&two_commits(), 40, 2);

    assert_eq!(row_text(&buffer, 0), "● 1234567 3d   Ann             short su…");
}

#[test]
fn ends_a_cut_subject_that_starts_with_a_variation_selector_emoji_on_an_ellipsis_within_its_column() {
    let log = line("1234567890abcdef", "", "", "1913600", "Ann", "♻️ refactor the thing that is far too long");

    let buffer = draw(&log, 40, 1);

    assert_eq!(buffer[(39, 0)].symbol(), "…");
}

#[test]
fn ends_a_cut_status_text_that_starts_with_a_variation_selector_emoji_on_an_ellipsis_within_its_room() {
    let failed = Loading::Failed("♻️ fatal: bad object in the repository history".to_string());

    let buffer = draw_loading(&three_commits(), 21, 4, "", &failed);

    assert_eq!(last_row(&buffer), "♻️  fatal: bad …  1/3 ");
}

#[test]
fn colours_hash_and_date_in_overlay_and_text_in_text_and_subtext() {
    let buffer = draw(&two_commits(), 60, 2);

    assert_eq!(buffer[(2, 0)].fg, Color::Rgb(0x6c, 0x70, 0x86));
    assert_eq!(buffer[(10, 0)].fg, Color::Rgb(0x6c, 0x70, 0x86));
    assert_eq!(buffer[(36, 0)].fg, Color::Rgb(0xcd, 0xd6, 0xf4));
    assert_eq!(buffer[(36, 1)].bg, Color::Reset);
}

#[test]
fn colours_author_in_subtext_apart_from_the_date() {
    let buffer = draw(&two_commits(), 60, 2);

    assert_eq!(buffer[(22, 0)].fg, Color::Rgb(0xa6, 0xad, 0xc8));
    assert_eq!(buffer[(22, 1)].fg, Color::Rgb(0xa6, 0xad, 0xc8));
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

#[test]
fn highlights_the_first_row_in_surface0_at_start() {
    let buffer = draw(&five_commits(), 40, 5);

    assert_eq!(highlighted_rows(&buffer), vec![0]);
    assert_eq!(buffer[(39, 0)].bg, SURFACE0);
    assert_eq!(buffer[(2, 0)].fg, Color::Rgb(0x6c, 0x70, 0x86));
}

#[test]
fn bolds_the_subject_of_the_selected_row_only() {
    let buffer = draw(&five_commits(), 40, 5);

    assert!(is_bold(&buffer, 0, "commit e"));
    assert!(!is_bold(&buffer, 1, "commit d"));
    assert!(!is_bold(&buffer, 0, "Ann"));
}

#[test]
fn j_moves_the_highlight_down_one_commit() {
    let buffer = draw_after(&five_commits(), 40, 5, "jj");

    assert_eq!(highlighted_rows(&buffer), vec![2]);
}

#[test]
fn j_scrolls_the_view_to_keep_the_selection_visible() {
    let buffer = draw_after(&five_commits(), 60, 3, "jjjj");

    assert!(row_text(&buffer, 0).contains("commit c"));
    assert!(row_text(&buffer, 2).contains("commit a"));
    assert_eq!(highlighted_rows(&buffer), vec![2]);
}

#[test]
fn j_on_the_last_commit_does_nothing() {
    let at_last = draw_after(&five_commits(), 40, 3, "jjjj");
    let past_last = draw_after(&five_commits(), 40, 3, "jjjjjjj");

    assert_eq!(at_last, past_last);
}

#[test]
fn k_moves_the_highlight_up_one_commit() {
    let buffer = draw_after(&five_commits(), 40, 5, "jjjk");

    assert_eq!(highlighted_rows(&buffer), vec![2]);
}

#[test]
fn k_scrolls_the_view_back_up_to_keep_the_selection_visible() {
    let buffer = draw_after(&five_commits(), 60, 3, "jjjjkkk");

    assert!(row_text(&buffer, 0).contains("commit d"));
    assert_eq!(highlighted_rows(&buffer), vec![0]);
}

#[test]
fn k_on_the_first_commit_does_nothing() {
    let at_first = draw_after(&five_commits(), 40, 3, "");
    let before_first = draw_after(&five_commits(), 40, 3, "kk");

    assert_eq!(at_first, before_first);
}

const CTRL: KeyModifiers = KeyModifiers::CONTROL;
const NONE: KeyModifiers = KeyModifiers::NONE;

fn twelve_commits() -> String {
    ["l", "k", "j", "i", "h", "g", "f", "e", "d", "c", "b", "a"]
        .map(|name| line(&name.repeat(8), "", "", "1913600", "Ann", &format!("commit {name}")))
        .join("\n")
}

#[test]
fn capital_g_highlights_the_last_commit() {
    let buffer = draw_after(&twelve_commits(), 60, 4, "G");

    assert!(row_text(&buffer, 3).contains("commit a"));
    assert_eq!(highlighted_rows(&buffer), vec![3]);
}

#[test]
fn g_after_capital_g_highlights_the_first_commit() {
    let buffer = draw_after(&twelve_commits(), 60, 4, "Gg");

    assert!(row_text(&buffer, 0).contains("commit l"));
    assert_eq!(highlighted_rows(&buffer), vec![0]);
}

#[test]
fn ctrl_d_moves_the_highlight_down_half_a_page() {
    let buffer = draw_chords(&twelve_commits(), 60, 4, &[('d', CTRL)]);

    assert_eq!(highlighted_rows(&buffer), vec![2]);
    assert!(row_text(&buffer, 2).contains("commit j"));
}

#[test]
fn ctrl_u_moves_the_highlight_up_half_a_page() {
    let buffer = draw_chords(&twelve_commits(), 60, 4, &[('d', CTRL), ('d', CTRL), ('u', CTRL)]);

    assert!(row_text(&buffer, highlighted_rows(&buffer)[0]).contains("commit j"));
}

#[test]
fn ctrl_d_and_ctrl_u_stop_at_the_edges_of_the_list() {
    let at_last = draw_after(&twelve_commits(), 60, 4, "G");
    let past_last = draw_chords(&twelve_commits(), 60, 4, &[('G', NONE), ('d', CTRL), ('d', CTRL)]);
    let at_first = draw_after(&twelve_commits(), 60, 4, "");
    let before_first = draw_chords(&twelve_commits(), 60, 4, &[('u', CTRL)]);

    assert_eq!(at_last, past_last);
    assert_eq!(at_first, before_first);
}

#[test]
fn g_on_the_first_commit_and_capital_g_on_the_last_do_nothing() {
    assert_eq!(draw_after(&twelve_commits(), 60, 4, ""), draw_after(&twelve_commits(), 60, 4, "g"));
    assert_eq!(draw_after(&twelve_commits(), 60, 4, "G"), draw_after(&twelve_commits(), 60, 4, "GG"));
}

#[test]
fn d_and_u_without_ctrl_do_nothing() {
    let start = draw_after(&twelve_commits(), 60, 4, "");

    assert_eq!(start, draw_after(&twelve_commits(), 60, 4, "du"));
    assert_eq!(draw_after(&twelve_commits(), 60, 4, "jjj"), draw_after(&twelve_commits(), 60, 4, "jjjdu"));
}

#[test]
fn a_half_page_is_at_least_one_row() {
    let buffer = draw_chords(&twelve_commits(), 60, 1, &[('d', CTRL)]);

    assert!(row_text(&buffer, 0).contains("commit k"));
}

const MAUVE: Color = Color::Rgb(0xcb, 0xa6, 0xf7);
const BLUE: Color = Color::Rgb(0x89, 0xb4, 0xfa);
const GREEN: Color = Color::Rgb(0xa6, 0xe3, 0xa1);
const PEACH: Color = Color::Rgb(0xfa, 0xb3, 0x87);
const PINK: Color = Color::Rgb(0xf5, 0xc2, 0xe7);
const TEAL: Color = Color::Rgb(0x94, 0xe2, 0xd5);
const YELLOW: Color = Color::Rgb(0xf9, 0xe2, 0xaf);
const RED: Color = Color::Rgb(0xf3, 0x8b, 0xa8);

fn graph(buffer: &Buffer, y: u16, width: u16) -> String {
    (0..width).map(|x| buffer[(x, y)].symbol().to_string()).collect()
}

fn branch_log() -> String {
    [
        line("ccccccc", "bbbbbbb", "", "1913600", "Ann", "c"),
        line("bbbbbbb", "aaaaaaa", "", "1913600", "Ann", "b"),
        line("sssssss", "aaaaaaa", "", "1913600", "Ann", "s"),
        line("aaaaaaa", "", "", "1913600", "Ann", "a"),
    ]
    .join("\n")
}

#[test]
fn keeps_the_first_parent_chain_in_the_same_lane() {
    let buffer = draw(&branch_log(), 40, 4);

    assert_eq!(graph(&buffer, 0, 3), "●  ");
    assert_eq!(graph(&buffer, 1, 3), "●  ");
    assert_eq!(graph(&buffer, 3, 1), "●");
}

#[test]
fn opens_a_lane_for_a_branch_and_joins_the_lane_of_its_parent() {
    let buffer = draw(&branch_log(), 40, 4);

    assert_eq!(graph(&buffer, 2, 3), "│ ●");
    assert_eq!(graph(&buffer, 3, 3), "●─╯");
}

fn merge_log() -> String {
    [
        line("mmmmmmm", "bbbbbbb sssssss", "", "1913600", "Ann", "m"),
        line("bbbbbbb", "aaaaaaa", "", "1913600", "Ann", "b"),
        line("sssssss", "aaaaaaa", "", "1913600", "Ann", "s"),
        line("aaaaaaa", "", "", "1913600", "Ann", "a"),
    ]
    .join("\n")
}

#[test]
fn opens_a_lane_for_the_second_parent_of_a_merge() {
    let buffer = draw(&merge_log(), 40, 4);

    assert_eq!(graph(&buffer, 0, 3), "●─╮");
    assert_eq!(graph(&buffer, 1, 3), "● │");
    assert_eq!(graph(&buffer, 2, 3), "│ ●");
    assert_eq!(graph(&buffer, 3, 3), "●─╯");
}

#[test]
fn opens_a_lane_for_each_parent_after_the_first_of_an_octopus_merge() {
    let log = [
        line("mmmmmmm", "bbbbbbb sssssss ttttttt", "", "1913600", "Ann", "m"),
        line("bbbbbbb", "", "", "1913600", "Ann", "b"),
    ]
    .join("\n");

    let buffer = draw(&log, 40, 2);

    assert_eq!(graph(&buffer, 0, 5), "●─╮─╮");
    assert_eq!(graph(&buffer, 1, 5), "● │ │");
}

fn tips(count: usize) -> String {
    (0..count)
        .map(|n| line(&format!("tip{n:04}"), "", "", "1913600", "Ann", "t"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn open_lanes_log(count: usize) -> String {
    let parents: Vec<String> = (0..count).map(|n| format!("par{n:04}")).collect();

    line("mmmmmmm", &parents.join(" "), "", "1913600", "Ann", "m")
}

#[test]
fn colours_each_lane_in_the_mocha_cycle() {
    let buffer = draw(&open_lanes_log(8), 120, 1);
    let colours: Vec<Color> = (0..8).map(|column| buffer[(2 * column, 0)].fg).collect();

    assert_eq!(colours, [MAUVE, BLUE, GREEN, PEACH, PINK, TEAL, YELLOW, RED]);
}

#[test]
fn restarts_the_cycle_after_the_ninth_lane() {
    let buffer = draw(&open_lanes_log(9), 120, 1);

    assert_eq!(buffer[(16, 0)].fg, MAUVE);
}

#[test]
fn a_lane_keeps_one_colour_along_its_whole_length() {
    let buffer = draw(&merge_log(), 40, 4);

    assert_eq!(buffer[(2, 0)].fg, BLUE);
    assert_eq!(buffer[(2, 1)].fg, BLUE);
    assert_eq!(buffer[(2, 2)].fg, BLUE);
    assert_eq!(buffer[(0, 1)].fg, MAUVE);
}

#[test]
fn a_lane_reusing_a_freed_column_takes_the_next_colour_of_the_cycle() {
    let log = format!("{}\n{}", merge_log(), tips(1));

    let buffer = draw(&log, 40, 5);

    assert_eq!(buffer[(0, 4)].fg, GREEN);
}

#[test]
fn links_commits_to_parents_given_as_full_hashes() {
    let full = |short: &str| format!("{short}{}", "0".repeat(33));
    let log = [
        line(&full("1111111"), &full("2222222"), "", "1913600", "Ann", "tip"),
        line(&full("2222222"), "", "", "1913600", "Ann", "root"),
        line(&full("3333333"), "", "", "1913600", "Ann", "other"),
    ]
    .join("\n");

    let buffer = draw(&log, 40, 3);

    assert!(row_text(&buffer, 1).starts_with("● 2222222"));
}

#[test]
fn does_not_link_commits_sharing_their_first_seven_characters() {
    let full = |tail: &str| format!("bbbbbbb{tail}{}", "0".repeat(32));
    let log = [
        line(&format!("aaaaaaa1{}", "0".repeat(32)), &full("1"), "", "1913600", "Ann", "child"),
        line(&full("2"), "", "", "1913600", "Ann", "unrelated"),
        line(&full("1"), "", "", "1913600", "Ann", "parent"),
    ]
    .join("\n");

    let buffer = draw(&log, 40, 3);

    assert_eq!(graph(&buffer, 1, 3), "│ ●");
    assert_eq!(graph(&buffer, 2, 3), "●  ");
}

#[test]
fn a_new_lane_takes_the_leftmost_free_column() {
    let log = [
        line("xxxxxxx", "x000000", "", "1913600", "Ann", "x"),
        line("yyyyyyy", "", "", "1913600", "Ann", "y"),
        line("wwwwwww", "w000000", "", "1913600", "Ann", "w"),
    ]
    .join("\n");

    let buffer = draw(&log, 40, 3);

    assert_eq!(graph(&buffer, 1, 3), "│ ●");
    assert_eq!(graph(&buffer, 2, 3), "│ ●");
}

fn badge_log(refs: &str) -> String {
    line("aaaaaaa", "", refs, "1913600", "Ann", "subject")
}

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

#[test]
fn shows_the_refs_of_a_commit_as_pills_before_its_message() {
    let log = badge_log("HEAD -> refs/heads/main, refs/remotes/origin/main, refs/remotes/origin/HEAD, tag: refs/tags/v1.0");

    let buffer = draw(&log, 80, 1);

    assert_eq!(
        row_text(&buffer, 0).trim_end(),
        "○ aaaaaaa 1d   Ann              main   origin/main   ◆ v1.0  subject"
    );
}

#[test]
fn paints_a_pill_on_its_name_between_two_spaces_and_leaves_the_separator_unpainted() {
    let log = [
        line("bbbbbbb", "aaaaaaa", "", "1913600", "Ann", "child"),
        badge_log("refs/heads/main, refs/remotes/origin/main"),
    ]
    .join("\n");
    let buffer = draw(&log, 80, 2);

    let start = column_of(&buffer, 1, " main ");
    let backgrounds: Vec<Color> = (start..start + 6).map(|x| buffer[(x, 1)].bg).collect();
    assert!(backgrounds.iter().all(|bg| *bg == backgrounds[0] && *bg != Color::Reset));
    assert_eq!(buffer[(start + 6, 1)].bg, Color::Reset);
    assert_eq!(buffer[(start + 7, 1)].bg, SURFACE1);
    let end = column_of(&buffer, 1, "origin/main ") + 11;
    assert_eq!(buffer[(end, 1)].bg, SURFACE1);
    assert_eq!(buffer[(end + 1, 1)].bg, Color::Reset);
}

#[test]
fn keeps_the_pill_background_on_the_selected_row() {
    let log = badge_log("refs/heads/main, refs/remotes/origin/main, tag: refs/tags/v1.0");
    let buffer = draw(&log, 80, 1);

    assert_eq!(cell_at(&buffer, 0, "main").bg, MAUVE);
    assert_eq!(cell_at(&buffer, 0, "origin/main").bg, SURFACE1);
    assert_eq!(cell_at(&buffer, 0, "v1.0").bg, YELLOW);
    assert_eq!(buffer[(79, 0)].bg, SURFACE0);
}

#[test]
fn colours_a_local_branch_pill_in_the_lane_colour_of_its_commit_with_dark_text() {
    let log = [
        line("ccccccc", "bbbbbbb", "", "1913600", "Ann", "c"),
        line("bbbbbbb", "aaaaaaa", "", "1913600", "Ann", "b"),
        line("sssssss", "aaaaaaa", "refs/heads/side", "1913600", "Ann", "s"),
        line("aaaaaaa", "", "", "1913600", "Ann", "a"),
    ]
    .join("\n");

    let buffer = draw(&log, 60, 4);

    let pill = cell_at(&buffer, 2, "side");
    assert_eq!(pill.bg, BLUE);
    assert_eq!(pill.fg, BASE);
}

#[test]
fn colours_a_remote_branch_pill_in_surface1_with_subtext() {
    let log = [
        line("bbbbbbb", "aaaaaaa", "", "1913600", "Ann", "child"),
        badge_log("refs/remotes/origin/main"),
    ]
    .join("\n");
    let buffer = draw(&log, 80, 2);

    let pill = cell_at(&buffer, 1, "origin/main");
    assert_eq!(pill.bg, SURFACE1);
    assert_eq!(pill.fg, SUBTEXT);
}

#[test]
fn colours_a_tag_pill_in_yellow_with_dark_text_and_keeps_its_diamond() {
    let buffer = draw(&badge_log("tag: refs/tags/v1.0"), 80, 1);

    let pill = cell_at(&buffer, 0, "◆ v1.0");
    assert_eq!(pill.bg, YELLOW);
    assert_eq!(pill.fg, BASE);
    assert_eq!(cell_at(&buffer, 0, "v1.0").bg, YELLOW);
}

fn is_bold(buffer: &Buffer, y: u16, text: &str) -> bool {
    cell_at(buffer, y, text).modifier.contains(ratatui::style::Modifier::BOLD)
}

#[test]
fn shows_the_branch_of_head_in_bold_without_a_head_pill() {
    let buffer = draw(&badge_log("HEAD -> refs/heads/main"), 80, 1);

    let row = row_text(&buffer, 0);
    assert!(!row.contains("HEAD"));
    assert!(row.starts_with("○ "));
    assert!(is_bold(&buffer, 0, "main"));
    assert_eq!(cell_at(&buffer, 0, "main").bg, MAUVE);
    assert_eq!(cell_at(&buffer, 0, "main").fg, BASE);
}

#[test]
fn bolds_only_the_branch_of_head_among_the_local_branches_of_its_commit() {
    let buffer = draw(&badge_log("refs/heads/alpha, HEAD -> refs/heads/zeta, refs/heads/beta"), 80, 1);

    assert_eq!(
        row_text(&buffer, 0).trim_end(),
        "○ aaaaaaa 1d   Ann              zeta   alpha   beta  subject"
    );
    assert!(is_bold(&buffer, 0, "zeta"));
    assert!(!is_bold(&buffer, 0, "alpha"));
    assert!(!is_bold(&buffer, 0, "beta"));
}

#[test]
fn shows_a_detached_head_as_a_bold_light_pill_with_dark_text() {
    let buffer = draw(&badge_log("refs/heads/zeta, HEAD"), 80, 1);

    assert!(column_of(&buffer, 0, "HEAD") < column_of(&buffer, 0, "zeta"));
    let pill = cell_at(&buffer, 0, "HEAD");
    assert!(row_text(&buffer, 0).starts_with("○ "));
    assert!(is_bold(&buffer, 0, "HEAD"));
    assert_eq!(pill.bg, TEXT);
    assert_eq!(pill.fg, BASE);
}

#[test]
fn gives_origin_head_no_badge() {
    let buffer = draw(&badge_log("refs/remotes/origin/HEAD"), 80, 1);

    assert_eq!(row_text(&buffer, 0), format!("{:<80}", "● aaaaaaa 1d   Ann             subject"));
}

#[test]
fn leaves_the_terminal_background_unpainted_around_pills() {
    let log = [
        line("bbbbbbb", "aaaaaaa", "", "1913600", "Ann", "child"),
        badge_log("refs/heads/main, tag: refs/tags/v1.0"),
    ]
    .join("\n");
    let buffer = draw(&log, 80, 2);

    let first_pill = column_of(&buffer, 1, " main ");
    let subject = column_of(&buffer, 1, "subject");
    assert!((0..first_pill).all(|x| buffer[(x, 1)].bg == Color::Reset));
    assert!((subject..80).all(|x| buffer[(x, 1)].bg == Color::Reset));
}

#[test]
fn truncates_the_message_after_the_pills_in_a_narrow_terminal() {
    let buffer = draw(&badge_log("refs/heads/main"), 43, 1);

    assert_eq!(row_text(&buffer, 0), "● aaaaaaa 1d   Ann              main  subj…");
}

#[test]
fn a_lane_passing_under_a_junction_keeps_its_vertical_line() {
    let log = [
        line("xxxxxxx", "aaaaaaa", "", "1913600", "Ann", "x"),
        line("yyyyyyy", "qqqqqqq", "", "1913600", "Ann", "y"),
        line("sssssss", "aaaaaaa", "", "1913600", "Ann", "s"),
        line("aaaaaaa", "", "", "1913600", "Ann", "a"),
        line("qqqqqqq", "", "", "1913600", "Ann", "q"),
    ]
    .join("\n");

    let buffer = draw(&log, 40, 5);

    assert_eq!(graph(&buffer, 3, 5), "●─│─╯");
    assert_eq!(buffer[(2, 3)].fg, BLUE);
}

#[test]
fn a_merge_parent_takes_the_column_freed_by_a_lane_ending_on_the_same_row() {
    let log = [
        line("xxxxxxx", "mmmmmmm", "", "1913600", "Ann", "x"),
        line("sssssss", "mmmmmmm", "", "1913600", "Ann", "s"),
        line("mmmmmmm", "bbbbbbb ppppppp", "", "1913600", "Ann", "m"),
        line("bbbbbbb", "", "", "1913600", "Ann", "b"),
        line("ppppppp", "", "", "1913600", "Ann", "p"),
    ]
    .join("\n");

    let buffer = draw(&log, 40, 5);

    assert!(row_text(&buffer, 2).starts_with("●─┤ mmmmmmm"));
    assert_eq!(buffer[(2, 2)].fg, GREEN);
    assert_eq!(graph(&buffer, 3, 3), "● │");
}

#[test]
fn orders_pills_head_then_local_then_remote_then_tags_keeping_git_order_within_a_kind() {
    let log = badge_log("tag: refs/tags/v1, refs/remotes/origin/feature/a, refs/heads/zeta, refs/heads/feature/a, HEAD -> refs/heads/main");

    let buffer = draw(&log, 100, 1);

    assert_eq!(
        row_text(&buffer, 0).trim_end(),
        "○ aaaaaaa 1d   Ann              main   zeta   feature/a   origin/feature/a   ◆ v1  subject"
    );
}

#[test]
fn colours_each_junction_segment_like_the_corner_that_ends_it() {
    let log = [
        line("mmmmmmm", "bbbbbbb sssssss ttttttt", "", "1913600", "Ann", "m"),
        line("bbbbbbb", "", "", "1913600", "Ann", "b"),
    ]
    .join("\n");

    let buffer = draw(&log, 40, 2);

    assert_eq!(graph(&buffer, 0, 5), "●─╮─╮");
    let colours: Vec<Color> = (1..5).map(|x| buffer[(x, 0)].fg).collect();
    assert_eq!(colours, [BLUE, BLUE, GREEN, GREEN]);
}

#[test]
fn draws_a_junction_across_four_lanes_without_a_gap() {
    let log = [
        line("mmmmmmm", "bbbbbbb sssssss ttttttt uuuuuuu", "", "1913600", "Ann", "m"),
        line("bbbbbbb", "", "", "1913600", "Ann", "b"),
    ]
    .join("\n");

    let buffer = draw(&log, 40, 2);

    assert_eq!(graph(&buffer, 0, 7), "●─╮─╮─╮");
}

#[test]
fn opens_a_lane_left_of_the_node_with_an_opening_corner_facing_right() {
    let log = [
        line("xxxxxxx", "ppppppp", "", "1913600", "Ann", "x"),
        line("yyyyyyy", "mmmmmmm", "", "1913600", "Ann", "y"),
        line("ppppppp", "", "", "1913600", "Ann", "p"),
        line("mmmmmmm", "bbbbbbb sssssss", "", "1913600", "Ann", "m"),
        line("bbbbbbb", "", "", "1913600", "Ann", "b"),
        line("sssssss", "", "", "1913600", "Ann", "s"),
    ]
    .join("\n");

    let buffer = draw(&log, 40, 6);

    assert_eq!(graph(&buffer, 3, 3), "╭─●");
}

fn many_branches_log(count: usize) -> String {
    let tips = (0..count).map(|n| line(&format!("{n:07x}"), "ba5e000", "", "1913600", "Ann", &format!("branch {n}")));

    tips.chain([line("ba5e000", "", "", "1913600", "Ann", "base")])
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn limits_the_graph_column_to_a_quarter_of_the_terminal_so_the_text_stays_visible() {
    let buffer = draw(&many_branches_log(60), 80, 61);

    assert_eq!(row_text(&buffer, 59).chars().skip(21).take(7).collect::<String>(), "000003b");
    assert!(row_text(&buffer, 59).contains("branch 59"));
    assert!(row_text(&buffer, 60).contains("base"));
}

#[test]
fn shows_a_graph_that_fits_in_a_quarter_of_the_terminal_in_full() {
    let buffer = draw(&open_lanes_log(7), 52, 1);

    assert_eq!(graph(&buffer, 0, 13), "●─╮─╮─╮─╮─╮─╮");
}

fn scrolled_graph(keys: &str, y: u16) -> String {
    graph(&draw_after(&many_branches_log(6), 24, 7, keys), y, 6)
}

#[test]
fn l_shifts_the_graph_window_one_lane_to_the_right() {
    assert_eq!(scrolled_graph("", 4), "│ │ │ ");
    assert_eq!(scrolled_graph("l", 4), "│ │ │ ");
    assert_eq!(scrolled_graph("ll", 4), "│ │ ● ");
    assert_eq!(scrolled_graph("lll", 4), "│ ●   ");
}

#[test]
fn h_shifts_the_graph_window_one_lane_to_the_left() {
    assert_eq!(scrolled_graph("llh", 5), scrolled_graph("l", 5));
    assert_eq!(scrolled_graph("lllh", 5), scrolled_graph("ll", 5));
}

#[test]
fn h_at_the_left_edge_and_l_at_the_right_edge_do_nothing() {
    assert_eq!(scrolled_graph("hhh", 5), scrolled_graph("", 5));
    assert_eq!(scrolled_graph("llllll", 5), scrolled_graph("lll", 5));
    assert_eq!(scrolled_graph("llllllhh", 5), scrolled_graph("l", 5));
}

#[test]
fn the_graph_window_is_shifted_by_the_same_amount_on_every_row() {
    assert_eq!(scrolled_graph("lll", 3), "●     ");
    assert_eq!(scrolled_graph("lll", 4), "│ ●   ");
    assert_eq!(scrolled_graph("lll", 5), "│ │ ● ");
    assert_eq!(scrolled_graph("lll", 6), "╯─╯─╯ ");
}

fn dimmed_cells(buffer: &Buffer, y: u16, width: u16) -> Vec<u16> {
    (0..width).filter(|&x| buffer[(x, y)].fg == SURFACE1).collect()
}

#[test]
fn dims_the_two_edge_cells_on_the_side_of_hidden_lanes() {
    let log = many_branches_log(6);

    assert_eq!(dimmed_cells(&draw_after(&log, 24, 7, ""), 4, 6), [4, 5]);
    assert_eq!(dimmed_cells(&draw_after(&log, 24, 7, "l"), 4, 6), [0, 1, 4, 5]);
    assert_eq!(dimmed_cells(&draw_after(&log, 24, 7, "lll"), 4, 6), [0, 1]);
}

#[test]
fn keeps_the_glyphs_of_the_dimmed_cells_and_shows_no_ellipsis_in_the_graph() {
    let log = many_branches_log(6);

    assert_eq!(graph(&draw_after(&log, 24, 7, ""), 4, 6), "│ │ │ ");
    assert_eq!(graph(&draw_after(&log, 24, 7, "l"), 4, 6), "│ │ │ ");
    assert_eq!(graph(&draw_after(&log, 24, 7, "lll"), 4, 6), "│ ●   ");
}

#[test]
fn dims_the_edge_cells_on_every_row_whatever_their_lane_colour() {
    let buffer = draw_after(&many_branches_log(6), 24, 7, "l");

    for y in 0..7 {
        assert_eq!(dimmed_cells(&buffer, y, 6), [0, 1, 4, 5]);
    }
}

#[test]
fn dims_no_edge_when_the_graph_window_is_under_five_cells() {
    let buffer = draw_after(&many_branches_log(6), 16, 7, "l");

    assert_eq!(dimmed_cells(&buffer, 4, 4), Vec::<u16>::new());
}

#[test]
fn dims_no_edge_when_the_graph_fits_in_the_window() {
    let buffer = draw(&open_lanes_log(3), 40, 1);

    assert_eq!(dimmed_cells(&buffer, 0, 5), Vec::<u16>::new());
}

#[test]
fn the_dimmed_cells_of_the_selected_row_differ_from_its_background() {
    let buffer = draw_after(&many_branches_log(6), 24, 7, "l");

    assert_eq!(dimmed_cells(&buffer, 0, 6), [0, 1, 4, 5]);
    for x in [0, 1, 4, 5] {
        assert_ne!(buffer[(x, 0)].fg, buffer[(x, 0)].bg);
    }
}

#[test]
fn h_and_l_keep_the_selection_and_j_and_k_bring_the_node_back() {
    let log = many_branches_log(6);

    assert_eq!(highlighted_rows(&draw_after(&log, 24, 7, "jjlh")), vec![2]);
    assert_eq!(draw_after(&log, 24, 7, "lljj"), draw_after(&log, 24, 7, "jj"));
    assert_eq!(draw_after(&log, 24, 7, "lljk"), draw_after(&log, 24, 7, ""));
}

fn parent_hash(n: usize, count: usize, last_parent: &str) -> String {
    if n + 1 == count {
        return last_parent.to_string();
    }

    format!("{:07x}", n + 1)
}

fn long_lane_log(mains: usize) -> String {
    let sides = [
        line("5100000", "r00t001", "", "1913600", "Ann", "side one"),
        line("5200000", "r00t002", "", "1913600", "Ann", "side two"),
    ];
    let chain = (0..mains).map(|n| {
        line(
            &format!("{n:07x}"),
            &parent_hash(n, mains, "r00t001"),
            "",
            "1913600",
            "Ann",
            &format!("main {n}"),
        )
    });

    sides
        .into_iter()
        .chain(chain)
        .chain([
            line("r00t001", "r00t002", "", "1913600", "Ann", "root one"),
            line("r00t002", "", "", "1913600", "Ann", "root two"),
        ])
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn keeps_two_lanes_open_from_the_first_row_to_the_last_across_the_resume_points() {
    let log = long_lane_log(1_100);

    for selected in [1_023, 1_024, 1_025] {
        let buffer = draw_after(&log, 60, 1, &"j".repeat(selected));

        assert_eq!(graph(&buffer, 0, 5), "│ │ ●", "selected {selected}");
        assert_eq!((buffer[(0, 0)].fg, buffer[(2, 0)].fg, buffer[(4, 0)].fg), (MAUVE, BLUE, GREEN));
    }
}

#[test]
fn draws_a_junction_across_a_free_column() {
    let log = [
        line("aaaaaaa", "ppppppp", "", "1913600", "Ann", "a"),
        line("bbbbbbb", "qqqqqqq", "", "1913600", "Ann", "b"),
        line("ccccccc", "ppppppp", "", "1913600", "Ann", "c"),
        line("qqqqqqq", "", "", "1913600", "Ann", "q"),
        line("ppppppp", "", "", "1913600", "Ann", "p"),
    ]
    .join("\n");

    let buffer = draw(&log, 60, 5);

    assert_eq!(graph(&buffer, 4, 5), "●───╯");
}

#[test]
fn leaves_a_free_column_left_of_a_junction_blank() {
    let log = [
        line("aaaaaaa", "xxxxxxx", "", "1913600", "Ann", "a"),
        line("bbbbbbb", "yyyyyyy", "", "1913600", "Ann", "b"),
        line("ccccccc", "yyyyyyy", "", "1913600", "Ann", "c"),
        line("xxxxxxx", "", "", "1913600", "Ann", "x"),
        line("yyyyyyy", "", "", "1913600", "Ann", "y"),
    ]
    .join("\n");

    let buffer = draw(&log, 60, 5);

    assert_eq!(graph(&buffer, 4, 5), "  ●─╯");
}

#[test]
fn dims_the_last_two_cells_when_two_cells_are_hidden() {
    let buffer = draw(&open_lanes_log(7), 44, 1);

    assert_eq!(graph(&buffer, 0, 11), "●─╮─╮─╮─╮─╮");
    assert_eq!(dimmed_cells(&buffer, 0, 11), [9, 10]);
}

#[test]
fn leaves_the_cells_past_the_graph_unpainted_at_the_right_edge() {
    let buffer = draw_after(&many_branches_log(6), 24, 7, "lll");

    assert_eq!(buffer[(5, 4)].fg, Color::Reset);
}

#[test]
fn draws_a_history_of_three_thousand_commits_from_its_last_row() {
    let log = (0..3_000)
        .map(|n| {
            line(
                &format!("{n:07x}"),
                &parent_hash(n, 3_000, ""),
                "",
                "1913600",
                "Ann",
                &format!("commit {n}"),
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    let buffer = draw_after(&log, 60, 50, "G");

    assert_eq!(graph(&buffer, 49, 1), "●");
    assert!(row_text(&buffer, 49).contains("commit 2999"));
    assert!(row_text(&buffer, 0).contains("commit 2950"));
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

#[test]
fn shows_the_selected_rank_over_the_total_right_aligned_in_overlay() {
    let buffer = draw_loading(&three_commits(), 60, 4, "", &Loading::Done);

    assert_eq!(last_row(&buffer), format!("{}1/3 ", " ".repeat(56)));
    assert_eq!(buffer[(56, 4)].fg, OVERLAY_COLOR);
    assert_eq!(buffer[(56, 4)].bg, Color::Reset);
}

#[test]
fn the_position_follows_the_selection() {
    assert!(last_row(&draw_loading(&three_commits(), 60, 4, "jj", &Loading::Done)).ends_with("3/3 "));
    assert!(last_row(&draw_loading(&three_commits(), 60, 4, "jjk", &Loading::Done)).ends_with("2/3 "));
    assert!(last_row(&draw_loading(&three_commits(), 60, 4, "G", &Loading::Done)).ends_with("3/3 "));
}

#[test]
fn ctrl_d_moves_the_same_half_page_while_reading_and_once_done() {
    let log = (0..100)
        .map(|index| {
            line(
                &format!("{:07x}", 100 - index),
                &format!("{:07x}", 99 - index),
                "",
                "1913600",
                "Ann",
                "commit",
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let chord = [('d', KeyModifiers::CONTROL)];

    let reading = draw_loading_chords(&log, 60, 20, &chord, &Loading::Reading);
    let done = draw_loading_chords(&log, 60, 20, &chord, &Loading::Done);

    assert!(last_row(&reading).ends_with("11/100… "));
    assert!(last_row(&done).ends_with("11/100 "));
}

#[test]
fn separates_thousands_with_commas_in_the_rank_and_the_total() {
    let log = (0..1_204)
        .map(|index| {
            line(
                &format!("{:07x}", 1_204 - index),
                &format!("{:07x}", 1_203 - index),
                "",
                "1913600",
                "Ann",
                "commit",
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    let buffer = draw_after(&log, 60, 5, &"j".repeat(1_113));

    assert!(last_row(&buffer).ends_with("1,114/1,204 "));
}

#[test]
fn follows_the_total_with_an_ellipsis_while_reading() {
    let buffer = draw_loading(&three_commits(), 60, 4, "j", &Loading::Reading);

    assert!(last_row(&buffer).ends_with("2/3… "));
    assert_eq!(buffer[(55, 4)].fg, OVERLAY_COLOR);
}

#[test]
fn no_longer_shows_the_loading_count() {
    let buffer = draw_loading(&three_commits(), 60, 4, "", &Loading::Reading);

    assert!(!last_row(&buffer).contains("loading"));
}

#[test]
fn keeps_the_list_height_while_reading_and_once_done() {
    let reading = draw_loading(&three_commits(), 60, 3, "", &Loading::Reading);
    let done = draw_loading(&three_commits(), 60, 3, "", &Loading::Done);

    assert!(row_text(&reading, 2).contains("first"));
    assert!(row_text(&done, 2).contains("first"));
}

#[test]
fn leaves_the_left_of_the_status_line_empty() {
    let buffer = draw_loading(&three_commits(), 60, 4, "", &Loading::Done);

    assert_eq!(last_row(&buffer)[..50].trim(), "");
}

#[test]
fn shows_the_first_line_of_the_failure_in_red_on_the_left_and_keeps_the_position_and_the_commits() {
    let failed = Loading::Failed("fatal: bad object\nsecond line".to_string());

    let buffer = draw_loading(&three_commits(), 60, 4, "", &failed);

    assert_eq!(last_row(&buffer), format!("fatal: bad object{}1/3 ", " ".repeat(39)));
    assert_eq!(buffer[(0, 4)].fg, Color::Rgb(0xf3, 0x8b, 0xa8));
    assert!(row_text(&buffer, 0).contains("third"));
}

#[test]
fn truncates_the_failure_to_the_room_left_by_the_position() {
    let failed = Loading::Failed("fatal: bad object in the repository history".to_string());

    let buffer = draw_loading(&three_commits(), 21, 4, "", &failed);

    assert_eq!(last_row(&buffer), "fatal: bad obj…  1/3 ");
}

fn glog_main() -> StatusContext {
    StatusContext {
        identity: Identity {
            name: "glog".to_string(),
            branch: "main".to_string(),
        },
        ..StatusContext::default()
    }
}

fn glog_filtered() -> StatusContext {
    StatusContext {
        filter: "feature ^main".to_string(),
        ..glog_main()
    }
}

fn draw_identified_loading(width: u16, loading: &Loading, identity: &StatusContext) -> Buffer {
    draw_identified(&three_commits(), width, 4, &[], loading, identity)
}

#[test]
fn shows_the_repository_the_branch_and_the_position_right_aligned_two_spaces_apart() {
    let buffer = draw_identified_loading(60, &Loading::Done, &glog_main());

    assert_eq!(last_row(&buffer), format!("{}glog   main   1/3 ", " ".repeat(42)));
}

#[test]
fn draws_the_repository_in_subtext_the_branch_as_a_bold_pill_and_the_position_in_overlay() {
    let buffer = draw_identified_loading(60, &Loading::Done, &glog_main());

    assert_eq!(buffer[(42, 4)].fg, SUBTEXT);
    assert_eq!(buffer[(42, 4)].bg, Color::Reset);
    for x in 48..54 {
        assert_eq!(buffer[(x, 4)].fg, BASE, "{x}");
        assert_eq!(buffer[(x, 4)].bg, TEXT, "{x}");
        assert!(buffer[(x, 4)].modifier.contains(Modifier::BOLD), "{x}");
    }
    assert_eq!(buffer[(56, 4)].fg, OVERLAY_COLOR);
    assert_eq!(buffer[(56, 4)].bg, Color::Reset);
}

#[test]
fn shows_a_detached_hash_where_the_branch_goes() {
    let detached = StatusContext {
        identity: Identity {
            name: "glog".to_string(),
            branch: "abc1234".to_string(),
        },
        ..StatusContext::default()
    };

    let buffer = draw_identified_loading(60, &Loading::Reading, &detached);

    assert!(last_row(&buffer).ends_with("glog   abc1234   1/3… "));
}

#[test]
fn shows_no_repository_when_its_name_is_only_spaces() {
    let blank = StatusContext {
        identity: Identity {
            name: "   ".to_string(),
            branch: "main".to_string(),
        },
        ..StatusContext::default()
    };

    assert_eq!(
        last_row(&draw_identified_loading(60, &Loading::Done, &blank)),
        format!("{} main   1/3 ", " ".repeat(48))
    );
}

#[test]
fn drops_the_repository_whole_then_the_branch_whole_on_a_narrow_terminal() {
    let identity = glog_main();

    assert!(last_row(&draw_identified_loading(18, &Loading::Done, &identity)).starts_with("glog   main   1/3 "));
    assert_eq!(
        last_row(&draw_identified_loading(17, &Loading::Done, &identity)),
        format!("{}  main   1/3 ", " ".repeat(4))
    );
    assert_eq!(last_row(&draw_identified_loading(12, &Loading::Done, &identity)), " main   1/3 ");
    assert_eq!(
        last_row(&draw_identified_loading(11, &Loading::Done, &identity)),
        format!("{}1/3 ", " ".repeat(7))
    );
    assert_eq!(last_row(&draw_identified_loading(4, &Loading::Done, &identity)), "1/3 ");
}

#[test]
fn shows_the_filter_between_the_repository_and_the_branch() {
    let buffer = draw_identified_loading(60, &Loading::Done, &glog_filtered());

    assert_eq!(last_row(&buffer), format!("{}glog  feature ^main   main   1/3 ", " ".repeat(27)));
    assert_eq!(buffer[(27, 4)].fg, SUBTEXT);
    assert_eq!(buffer[(33, 4)].fg, SUBTEXT);
}

#[test]
fn drops_the_repository_then_the_filter_then_the_branch_on_a_narrow_terminal() {
    let identity = glog_filtered();

    assert!(last_row(&draw_identified_loading(33, &Loading::Done, &identity)).starts_with("glog  feature ^main   main   1/3 "));
    assert_eq!(
        last_row(&draw_identified_loading(32, &Loading::Done, &identity)),
        "     feature ^main   main   1/3 "
    );
    assert_eq!(
        last_row(&draw_identified_loading(27, &Loading::Done, &identity)),
        "feature ^main   main   1/3 "
    );
    assert_eq!(
        last_row(&draw_identified_loading(26, &Loading::Done, &identity)),
        format!("{} main   1/3 ", " ".repeat(14))
    );
    assert_eq!(last_row(&draw_identified_loading(12, &Loading::Done, &identity)), " main   1/3 ");
    assert_eq!(
        last_row(&draw_identified_loading(11, &Loading::Done, &identity)),
        format!("{}1/3 ", " ".repeat(7))
    );
    assert_eq!(last_row(&draw_identified_loading(4, &Loading::Done, &identity)), "1/3 ");
}

#[test]
fn keeps_the_repository_the_branch_and_the_position_on_the_right_of_the_failure() {
    let failed = Loading::Failed("fatal: bad".to_string());

    let buffer = draw_identified_loading(60, &failed, &glog_main());

    assert_eq!(last_row(&buffer), format!("fatal: bad{}glog   main   1/3 ", " ".repeat(32)));
    assert_eq!(buffer[(0, 4)].fg, RED);
    assert_eq!(buffer[(42, 4)].fg, SUBTEXT);
}

#[test]
fn shortens_the_failure_before_dropping_the_repository_or_the_branch() {
    let failed = Loading::Failed("fatal: bad object in the repository history".to_string());

    let kept_both = draw_identified_loading(61, &failed, &glog_main());
    let kept_none = draw_identified_loading(11, &failed, &glog_main());

    assert_eq!(last_row(&kept_both), "fatal: bad object in the repository hist…  glog   main   1/3 ");
    assert_eq!(last_row(&kept_none), "fata…  1/3 ");
}

fn selected_row(buffer: &Buffer) -> Option<u16> {
    (0..buffer.area.height).find(|&y| buffer[(0, y)].bg == SURFACE0)
}

#[test]
fn keeps_the_selection_on_the_same_commit_when_more_commits_arrive() {
    let log = three_commits();
    let mut history = History::default();
    let mut commits = parse(&log).into_iter();
    history.push(commits.next().unwrap());
    history.push(commits.next().unwrap());
    let mut terminal = Terminal::new(TestBackend::new(60, 5)).unwrap();
    let view = fit(press(View::default(), 'j', KeyModifiers::NONE, history.len(), 2), history.len(), 5, 0);
    let session = Session { view, ..Session::default() };
    terminal
        .draw(|frame| render(frame, &history, &session, &Loading::Reading, &StatusContext::default(), NOW))
        .unwrap();
    let before = selected_row(terminal.backend().buffer());

    history.push(commits.next().unwrap());
    let session = Session {
        view: fit(view, history.len(), 5, 0),
        ..Session::default()
    };
    terminal
        .draw(|frame| render(frame, &history, &session, &Loading::Reading, &StatusContext::default(), NOW))
        .unwrap();
    let buffer = terminal.backend().buffer();

    assert_eq!(before, Some(1));
    assert_eq!(selected_row(buffer), before);
    assert!(row_text(buffer, 1).contains("second"));
}

fn node_cell(buffer: &Buffer, y: u16) -> Option<u16> {
    (0..6).find(|&x| matches!(buffer[(x, y)].symbol(), "●" | "○"))
}

fn assert_node_shown(buffer: &Buffer) {
    let y = selected_row(buffer).unwrap();
    let node = node_cell(buffer, y).unwrap_or_else(|| panic!("no node on the selected row {y}"));

    assert!(!dimmed_cells(buffer, y, 6).contains(&node), "node at {node} is in a dimmed edge");
}

#[test]
fn shows_the_node_of_the_selected_commit_after_each_j() {
    let log = many_branches_log(6);

    for presses in 0..=5 {
        assert_node_shown(&draw_after(&log, 24, 7, &"j".repeat(presses)));
    }
}

#[test]
fn shows_the_node_of_the_selected_commit_after_g_and_big_jumps() {
    let log = many_branches_log(6);
    let down = [('d', KeyModifiers::CONTROL)];
    let up = [('u', KeyModifiers::CONTROL)];

    assert_node_shown(&draw_chords(&log, 24, 7, &down));
    assert_node_shown(&draw_chords(&log, 24, 7, &[down[0], down[0]]));
    assert_node_shown(&draw_chords(&log, 24, 7, &[down[0], down[0], up[0]]));
    assert_node_shown(&draw_after(&log, 24, 7, "G"));
    assert_node_shown(&draw_after(&log, 24, 7, "Gg"));
    assert_node_shown(&draw_after(&log, 24, 7, "jjjjjg"));
}

#[test]
fn leaves_the_window_where_it_is_when_the_node_is_already_visible() {
    let log = many_branches_log(6);

    assert_eq!(dimmed_cells(&draw_after(&log, 24, 7, "j"), 1, 6), [4, 5]);
    assert_eq!(dimmed_cells(&draw_after(&log, 24, 7, "jjjjjk"), 4, 6), [0, 1]);
}

#[test]
fn shifts_the_window_by_the_least_amount_towards_the_node_on_either_side() {
    let log = many_branches_log(6);

    assert_eq!(dimmed_cells(&draw_after(&log, 24, 7, "jj"), 2, 6), [0, 1, 4, 5]);
    assert_eq!(graph(&draw_after(&log, 24, 7, "jj"), 2, 6), "│ ●   ");
    assert_eq!(dimmed_cells(&draw_after(&log, 24, 7, "jjjjjkk"), 3, 6), [0, 1, 4, 5]);
    assert_eq!(graph(&draw_after(&log, 24, 7, "jjjjjkk"), 3, 6), "│ ●   ");
}

#[test]
fn keeps_the_edge_on_the_side_of_hidden_lanes_after_a_follow() {
    let log = many_branches_log(6);

    assert_eq!(dimmed_cells(&draw_after(&log, 24, 7, "jjjjj"), 5, 6), [0, 1]);
    assert_eq!(dimmed_cells(&draw_after(&log, 24, 7, "jjjjjg"), 0, 6), [4, 5]);
}

#[test]
fn changes_nothing_on_a_graph_that_fits_in_the_window() {
    let log = many_branches_log(3);

    assert_eq!(dimmed_cells(&draw_after(&log, 40, 4, "jjj"), 2, 5), Vec::<u16>::new());
    assert_eq!(graph(&draw_after(&log, 40, 4, "jj"), 2, 5), "│ │ ●");
}

fn edge(dimmed: bool) -> usize {
    if dimmed {
        return 2;
    }

    0
}

fn is_revealed(offset: usize, cell: usize, graph_width: usize, window: usize) -> bool {
    let start = offset * 2;
    let left_edge = edge(window >= 5 && offset > 0);
    let right_edge = edge(window >= 5 && start + window < graph_width);

    cell >= start + left_edge && cell + right_edge < start + window
}

#[test]
fn reveal_offset_is_the_closest_offset_that_shows_the_node_whatever_the_geometry() {
    for max_lanes in 1..=12 {
        for terminal_width in 0..=60 {
            let graph_width = 2 * max_lanes - 1;
            let window = graph_width.min(terminal_width / 4);
            let max = max_offset(max_lanes, terminal_width);

            for node_column in 0..max_lanes {
                let cell = 2 * node_column;
                let revealable: Vec<usize> = (0..=max).filter(|&o| is_revealed(o, cell, graph_width, window)).collect();
                if revealable.is_empty() {
                    continue;
                }

                for offset in 0..=max + 2 {
                    let closest = revealable.iter().copied().min_by_key(|&o| o.abs_diff(offset)).unwrap();
                    let got = reveal_offset(offset, node_column, max_lanes, terminal_width);

                    assert_eq!(
                        got.abs_diff(offset),
                        closest.abs_diff(offset),
                        "{max_lanes} {terminal_width} {node_column} {offset}"
                    );
                    assert!(revealable.contains(&got), "{max_lanes} {terminal_width} {node_column} {offset}: {got}");
                }
            }
        }
    }
}

#[test]
fn h_and_l_can_scroll_the_window_until_the_selected_node_is_hidden() {
    let log = many_branches_log(6);

    assert_eq!(node_cell(&draw_after(&log, 24, 7, "jj"), 2), Some(2));
    assert_eq!(node_cell(&draw_after(&log, 24, 7, "jjll"), 2), None);
    assert_eq!(dimmed_cells(&draw_after(&log, 24, 7, "jjll"), 2, 6), [0, 1]);
}

#[test]
fn the_window_stays_where_h_and_l_left_it_while_the_selection_does_not_change() {
    let log = many_branches_log(6);

    assert_eq!(draw_after(&log, 24, 7, "jjllh"), draw_after(&log, 24, 7, "jjl"));
    assert_eq!(draw_after(&log, 24, 7, "jjllhl"), draw_after(&log, 24, 7, "jjll"));
}

#[test]
fn the_next_change_of_selection_brings_the_node_back_after_h_or_l() {
    let log = many_branches_log(6);

    assert_node_shown(&draw_after(&log, 24, 7, "jjllj"));
    assert_node_shown(&draw_after(&log, 24, 7, "jjllk"));
    assert_node_shown(&draw_after(&log, 24, 7, "lG"));
}

#[test]
fn a_move_that_keeps_the_selection_leaves_the_window_where_it_is() {
    let log = many_branches_log(6);

    assert_eq!(draw_after(&log, 24, 7, "llg"), draw_after(&log, 24, 7, "ll"));
    assert_eq!(draw_after(&log, 24, 7, "Gllj"), draw_after(&log, 24, 7, "Gll"));
}

fn press_key(code: KeyCode) -> Input {
    Input::Key(KeyEvent::new(code, KeyModifiers::NONE))
}

#[test]
fn escape_and_backspace_leave_the_view_as_it_was() {
    let inputs = [press_key(KeyCode::Char('j')), press_key(KeyCode::Esc), press_key(KeyCode::Backspace)];

    let buffer = draw_inputs(&five_commits(), 40, 5, &inputs);

    assert_eq!(buffer, draw_after(&five_commits(), 40, 5, "j"));
}

#[test]
fn a_batch_of_commits_pushed_between_two_keys_joins_the_history() {
    let batch = line("9999999", "", "", "1913600", "Ann", "pushed");
    let inputs = [press_key(KeyCode::Char('G')), Input::Commits(batch), press_key(KeyCode::Char('G'))];

    let buffer = draw_inputs(&five_commits(), 60, 5, &inputs);

    assert!(last_row(&buffer).ends_with("6/6 "));
    assert!(row_text(&buffer, 4).contains("pushed"));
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

#[test]
fn a_search_moves_the_selection_to_a_commit_containing_the_query() {
    let buffer = searched(&five_commits(), 5, "commit c");

    assert_eq!(highlighted_rows(&buffer), vec![2]);
}

#[test]
fn a_match_is_found_in_the_author_the_short_hash_or_a_ref_name() {
    let log = [
        commit("1111111", "", "Ann", "first"),
        commit("2222222", "", "Bob", "second"),
        commit("3333333", "", "Cat", "third"),
        commit("4444444", "refs/remotes/origin/topic", "Dan", "fourth"),
    ]
    .join("\n");

    assert_eq!(highlighted_rows(&searched(&log, 4, "Bob")), vec![1]);
    assert_eq!(highlighted_rows(&searched(&log, 4, "333")), vec![2]);
    assert_eq!(highlighted_rows(&searched(&log, 4, "topic")), vec![3]);
}

#[test]
fn the_query_is_compared_field_by_field() {
    let log = [commit("1111111", "", "Ann", "xyz"), commit("2222222", "", "Bob", "other")].join("\n");

    assert_eq!(highlighted_rows(&searched(&log, 2, "Annxyz")), vec![0]);
    assert_eq!(highlighted_rows(&searched(&log, 2, "Ann xyz")), vec![0]);
    assert_eq!(highlighted_rows(&searched(&log, 2, "Bobother")), vec![0]);
}

#[test]
fn a_commit_with_the_query_several_times_is_a_single_match() {
    let log = [
        commit("1111111", "", "Ann", "start"),
        commit("2222222", "", "Bob", "aa aa aa"),
        commit("3333333", "", "Cat", "other"),
        commit("4444444", "", "Dan", "aa"),
    ]
    .join("\n");
    let twice = [searching("aa"), searching("aa")].concat();

    assert_eq!(highlighted_rows(&draw_inputs(&log, 60, 4, &searching("aa"))), vec![1]);
    assert_eq!(highlighted_rows(&draw_inputs(&log, 60, 4, &twice)), vec![3]);
}

#[test]
fn a_pasted_hash_longer_than_seven_characters_matches_the_commit_it_starts_with() {
    let log = [
        commit("1234567890abcdef", "", "Ann", "first"),
        commit("fedcba0987654321", "", "Bob", "second"),
    ]
    .join("\n");

    assert_eq!(highlighted_rows(&searched(&log, 2, "fedcba0987")), vec![1]);
    assert_eq!(highlighted_rows(&searched(&log, 2, "ffffffffff")), vec![0]);
}

#[test]
fn the_query_is_a_literal_text() {
    let log = [
        commit("1111111", "", "Ann", "start"),
        commit("2222222", "", "Bob", "axb"),
        commit("3333333", "", "Cat", "a.b (c)"),
    ]
    .join("\n");

    assert_eq!(highlighted_rows(&searched(&log, 3, "a.b")), vec![2]);
    assert_eq!(highlighted_rows(&searched(&log, 3, "(c")), vec![2]);
}

#[test]
fn a_tab_in_a_subject_is_drawn_as_a_space() {
    let log = commit("1111111", "", "Ann", "a\tb");

    let buffer = draw(&log, 60, 1);

    assert!(row_text(&buffer, 0).contains("a b"));
}

#[test]
fn a_right_to_left_override_in_a_subject_is_drawn_as_its_code_point() {
    let log = commit("1111111", "", "Ann", "a\u{202e}b");

    let buffer = draw(&log, 80, 1);

    assert!(row_text(&buffer, 0).contains("a<U+202E>b"));
}

#[test]
fn a_right_to_left_override_in_an_author_is_drawn_as_its_code_point() {
    let log = commit("1111111", "", "A\u{202e}nn", "subject");

    let buffer = draw(&log, 80, 1);

    assert!(row_text(&buffer, 0).contains("A<U+202E>nn"));
}

#[test]
fn a_search_finds_a_subject_with_a_tab_as_it_is_displayed() {
    let log = [commit("1111111", "", "Ann", "start"), commit("2222222", "", "Bob", "a\tb")].join("\n");

    assert_eq!(highlighted_rows(&searched(&log, 2, "a b")), vec![1]);
}

#[test]
fn a_lowercase_query_ignores_the_case() {
    let log = [commit("1111111", "", "Ann", "start"), commit("2222222", "", "Bob", "Fix typo")].join("\n");

    assert_eq!(highlighted_rows(&searched(&log, 2, "fix")), vec![1]);
}

#[test]
fn a_lowercase_query_finds_a_capitalised_non_ascii_field() {
    let log = [commit("1111111", "", "Ann", "start"), commit("2222222", "", "Bob", "Été")].join("\n");

    assert_eq!(highlighted_rows(&searched(&log, 2, "été")), vec![1]);
}

#[test]
fn a_query_with_a_capital_respects_the_case() {
    let log = [
        commit("1111111", "", "Ann", "start"),
        commit("2222222", "", "Bob", "fix bug"),
        commit("3333333", "", "Cat", "Fix typo"),
    ]
    .join("\n");
    let from_last = [typed("jj"), searching("Fix")].concat();

    assert_eq!(highlighted_rows(&searched(&log, 3, "Fix")), vec![2]);
    assert_eq!(highlighted_rows(&searched(&log, 3, "FIX")), vec![0]);
    assert_eq!(highlighted_rows(&draw_inputs(&log, 60, 3, &from_last)), vec![2]);
}

#[test]
fn the_case_rule_applies_to_the_hash() {
    let log = [commit("1111111", "", "Ann", "start"), commit("e15d444", "", "Bob", "second")].join("\n");

    assert_eq!(highlighted_rows(&searched(&log, 2, "e15d444")), vec![1]);
    assert_eq!(highlighted_rows(&searched(&log, 2, "E15D444")), vec![0]);
}

#[test]
fn the_selection_does_not_move_while_typing() {
    let buffer = draw_inputs(&five_commits(), 60, 5, &typed("/commit c"));

    assert_eq!(highlighted_rows(&buffer), vec![0]);
}

#[test]
fn a_search_goes_to_the_first_match_strictly_after_the_selection_and_wraps_to_the_top() {
    let after_third = [typed("jj"), searching("commit")].concat();
    let from_last = [typed("G"), searching("commit")].concat();
    let alone = [typed("jj"), searching("commit c")].concat();

    assert_eq!(highlighted_rows(&draw_inputs(&five_commits(), 60, 5, &after_third)), vec![3]);
    assert_eq!(highlighted_rows(&draw_inputs(&five_commits(), 60, 5, &from_last)), vec![0]);
    assert_eq!(highlighted_rows(&draw_inputs(&five_commits(), 60, 5, &alone)), vec![2]);
}

#[test]
fn a_search_without_match_leaves_the_selection_in_place() {
    let inputs = [typed("jj"), searching("nothing like it")].concat();

    let buffer = draw_inputs(&five_commits(), 60, 5, &inputs);

    assert_eq!(highlighted_rows(&buffer), vec![2]);
    assert_eq!(last_row(&buffer), format!("/nothing like it  no match{}3/5 ", " ".repeat(30)));
}

#[test]
fn the_list_scrolls_just_enough_to_show_the_match() {
    let buffer = searched(&five_commits(), 3, "commit a");

    assert!(row_text(&buffer, 0).contains("commit c"));
    assert_eq!(highlighted_rows(&buffer), vec![2]);
}

#[test]
fn the_graph_window_follows_the_node_of_the_match() {
    let log = many_branches_log(6);

    assert_node_shown(&draw_inputs(&log, 24, 7, &searching("branch 5")));
}

#[test]
fn the_input_is_read_at_the_left_of_the_status_line_after_a_slash() {
    let buffer = draw_inputs(&five_commits(), 40, 5, &typed("/ab"));

    assert_eq!(last_row(&buffer).trim_end(), format!("/ab{}1/5", " ".repeat(33)));
}

#[test]
fn the_cursor_sits_after_the_last_typed_character() {
    assert_eq!(cursor_after(&five_commits(), 40, 5, &typed("/")), Some((1, 5)));
    assert_eq!(cursor_after(&five_commits(), 40, 5, &typed("/abc")), Some((4, 5)));
}

#[test]
fn the_input_closes_after_enter() {
    let buffer = searched(&five_commits(), 5, "commit c");

    assert_eq!(last_row(&buffer), format!("/commit c  1/1{}3/5 ", " ".repeat(42)));
}

#[test]
fn enter_on_an_empty_input_does_nothing_and_leaves_it_open() {
    let inputs = [typed("/"), vec![press_key(KeyCode::Enter)]].concat();

    assert_eq!(cursor_after(&five_commits(), 40, 5, &inputs), Some((1, 5)));

    let more = [inputs, typed("commit c"), vec![press_key(KeyCode::Enter)]].concat();

    assert_eq!(highlighted_rows(&draw_inputs(&five_commits(), 60, 5, &more)), vec![2]);
}

#[test]
fn the_navigation_keys_are_characters_of_the_query_during_the_input() {
    let buffer = draw_inputs(&five_commits(), 60, 5, &typed("/qjknNgGhl"));

    assert!(last_row(&buffer).starts_with("/qjknNgGhl"));
    assert_eq!(highlighted_rows(&buffer), vec![0]);
}

#[test]
fn backspace_erases_the_last_character_of_the_input() {
    let inputs = [typed("/abc"), vec![press_key(KeyCode::Backspace)]].concat();

    let buffer = draw_inputs(&five_commits(), 40, 5, &inputs);

    assert!(last_row(&buffer).starts_with("/ab "));
    assert_eq!(cursor_after(&five_commits(), 40, 5, &inputs), Some((3, 5)));
}

#[test]
fn backspace_corrects_the_query_before_enter() {
    let inputs = [
        typed("/commit x"),
        vec![press_key(KeyCode::Backspace)],
        typed("c"),
        vec![press_key(KeyCode::Enter)],
    ]
    .concat();

    assert_eq!(highlighted_rows(&draw_inputs(&five_commits(), 60, 5, &inputs)), vec![2]);
}

#[test]
fn backspace_on_an_empty_input_closes_it() {
    let inputs = [typed("/"), vec![press_key(KeyCode::Backspace)]].concat();

    let buffer = draw_inputs(&five_commits(), 40, 5, &inputs);

    assert_eq!(last_row(&buffer).trim(), "1/5");
}

#[test]
fn backspace_outside_the_input_does_nothing() {
    let buffer = draw_inputs(&five_commits(), 40, 5, &[press_key(KeyCode::Backspace)]);

    assert_eq!(buffer, draw(&five_commits(), 40, 5));
}

#[test]
fn escape_closes_the_input_without_searching() {
    let inputs = [typed("/commit c"), vec![press_key(KeyCode::Esc)]].concat();

    let buffer = draw_inputs(&five_commits(), 40, 5, &inputs);

    assert_eq!(buffer, draw(&five_commits(), 40, 5));
}

#[test]
fn an_abandoned_input_leaves_the_previous_search_intact() {
    let abandoned = [searching("commit d"), typed("/commit e"), vec![press_key(KeyCode::Esc)]].concat();
    let again = [abandoned.clone(), searching("commit")].concat();

    let buffer = draw_inputs(&five_commits(), 60, 5, &abandoned);

    assert_eq!(highlighted_rows(&buffer), vec![1]);
    assert_eq!(buffer, draw_inputs(&five_commits(), 60, 5, &searching("commit d")));
    assert_eq!(highlighted_rows(&draw_inputs(&five_commits(), 60, 5, &again)), vec![2]);
}

#[test]
fn opening_the_input_keeps_the_list_height_and_the_half_page() {
    let log = twelve_commits();
    let list = |buffer: &Buffer| (0..12).map(|y| row_text(buffer, y)).collect::<Vec<_>>();
    let half_page = [
        searching("nothing like it"),
        vec![Input::Key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL))],
    ]
    .concat();

    assert_eq!(list(&draw_inputs(&log, 60, 12, &[])), list(&draw_inputs(&log, 60, 12, &typed("/"))));
    assert_eq!(highlighted_rows(&draw_inputs(&log, 60, 12, &half_page)), vec![6]);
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

fn selected_after(log: &str, keys: &str) -> Vec<u16> {
    let inputs = [searching("Bob"), typed(keys)].concat();

    highlighted_rows(&draw_inputs(log, 60, 5, &inputs))
}

#[test]
fn n_selects_the_next_match_down() {
    assert_eq!(selected_after(&bob_on_rows_one_and_three(), "n"), vec![3]);
}

#[test]
fn n_after_the_last_match_goes_to_the_first() {
    assert_eq!(selected_after(&bob_on_rows_one_and_three(), "nn"), vec![1]);
}

#[test]
fn n_starts_from_the_selection_after_j_or_k_moved_away_from_a_match() {
    assert_eq!(selected_after(&bob_on_rows_one_and_three(), "jn"), vec![3]);
    assert_eq!(selected_after(&bob_on_rows_one_and_three(), "jjn"), vec![1]);
    assert_eq!(selected_after(&bob_on_rows_one_and_three(), "kn"), vec![1]);
}

#[test]
fn n_with_a_single_match_stays_on_it_or_returns_to_it() {
    let log = bob_on_rows_one_and_three();
    let inputs = [searching("commit d"), typed("n")].concat();

    assert_eq!(highlighted_rows(&draw_inputs(&log, 60, 5, &inputs)), vec![1]);

    let away = [searching("commit d"), typed("jjn")].concat();

    assert_eq!(highlighted_rows(&draw_inputs(&log, 60, 5, &away)), vec![1]);
}

#[test]
fn n_does_nothing_without_a_search_or_without_a_match() {
    let log = bob_on_rows_one_and_three();

    assert_eq!(draw_after(&log, 60, 5, "jn"), draw_after(&log, 60, 5, "j"));

    let inputs = [searching("nothing like it"), typed("jn")].concat();

    assert_eq!(highlighted_rows(&draw_inputs(&log, 60, 5, &inputs)), vec![1]);
}

#[test]
fn control_n_and_control_capital_n_do_not_move_between_matches() {
    let control = |character| Input::Key(KeyEvent::new(KeyCode::Char(character), KeyModifiers::CONTROL));
    let inputs = [searching("Bob"), vec![control('n'), control('N')]].concat();

    assert_eq!(highlighted_rows(&draw_inputs(&bob_on_rows_one_and_three(), 60, 5, &inputs)), vec![1]);
}

#[test]
fn n_scrolls_the_list_just_enough_to_show_the_match() {
    let inputs = [searching("Bob"), typed("n")].concat();

    let buffer = draw_inputs(&bob_on_rows_one_and_three(), 60, 2, &inputs);

    assert!(row_text(&buffer, 0).contains("commit c"));
    assert_eq!(highlighted_rows(&buffer), vec![1]);
}

#[test]
fn the_graph_window_follows_the_node_of_the_match_reached_by_n() {
    let log = many_branches_log(6);
    let inputs = [searching("branch"), typed("ll"), typed("n")].concat();

    assert_node_shown(&draw_inputs(&log, 24, 7, &inputs));
}

#[test]
fn n_walks_the_matches_of_the_previous_search_after_an_abandoned_input() {
    let inputs = [searching("Bob"), typed("/zzz"), vec![press_key(KeyCode::Esc)], typed("n")].concat();

    assert_eq!(highlighted_rows(&draw_inputs(&bob_on_rows_one_and_three(), 60, 5, &inputs)), vec![3]);
}

#[test]
fn capital_n_selects_the_previous_match_up() {
    assert_eq!(selected_after(&bob_on_rows_one_and_three(), "nN"), vec![1]);
}

#[test]
fn capital_n_before_the_first_match_goes_to_the_last() {
    assert_eq!(selected_after(&bob_on_rows_one_and_three(), "N"), vec![3]);
}

#[test]
fn capital_n_starts_from_the_selection_after_j_or_k_moved_away_from_a_match() {
    assert_eq!(selected_after(&bob_on_rows_one_and_three(), "jN"), vec![1]);
    assert_eq!(selected_after(&bob_on_rows_one_and_three(), "jjN"), vec![1]);
    assert_eq!(selected_after(&bob_on_rows_one_and_three(), "kN"), vec![3]);
}

#[test]
fn capital_n_with_a_single_match_stays_on_it_or_returns_to_it() {
    let log = bob_on_rows_one_and_three();
    let inputs = [searching("commit d"), typed("N")].concat();

    assert_eq!(highlighted_rows(&draw_inputs(&log, 60, 5, &inputs)), vec![1]);

    let away = [searching("commit d"), typed("jjN")].concat();

    assert_eq!(highlighted_rows(&draw_inputs(&log, 60, 5, &away)), vec![1]);
}

#[test]
fn capital_n_does_nothing_without_a_search_or_without_a_match() {
    let log = bob_on_rows_one_and_three();

    assert_eq!(draw_after(&log, 60, 5, "jN"), draw_after(&log, 60, 5, "j"));

    let inputs = [searching("nothing like it"), typed("jN")].concat();

    assert_eq!(highlighted_rows(&draw_inputs(&log, 60, 5, &inputs)), vec![1]);
}

#[test]
fn capital_n_scrolls_the_list_just_enough_to_show_the_match() {
    let inputs = [searching("Bob"), typed("N")].concat();

    let buffer = draw_inputs(&bob_on_rows_one_and_three(), 60, 2, &inputs);

    assert!(row_text(&buffer, 0).contains("commit c"));
    assert_eq!(highlighted_rows(&buffer), vec![1]);
}

#[test]
fn the_graph_window_follows_the_node_of_the_match_reached_by_capital_n() {
    let log = many_branches_log(6);
    let inputs = [searching("branch"), typed("ll"), typed("N")].concat();

    assert_node_shown(&draw_inputs(&log, 24, 7, &inputs));
}

#[test]
fn capital_n_walks_the_matches_of_the_previous_search_after_an_abandoned_input() {
    let inputs = [searching("Bob"), typed("/zzz"), vec![press_key(KeyCode::Esc)], typed("N")].concat();

    assert_eq!(highlighted_rows(&draw_inputs(&bob_on_rows_one_and_three(), 60, 5, &inputs)), vec![3]);
}

fn status_after(log: &str, width: u16, inputs: &[Input], identity: &StatusContext) -> String {
    last_row(&draw_inputs_identified(log, width, 5, inputs, &Loading::Done, identity))
}

fn bob_search() -> Vec<Input> {
    searching("Bob")
}

#[test]
fn an_active_search_shows_its_query_and_its_rank_on_the_left_of_the_status_line() {
    let status = status_after(&bob_on_rows_one_and_three(), 40, &bob_search(), &StatusContext::default());

    assert_eq!(status, format!("/Bob  1/2{}2/5 ", " ".repeat(27)));
}

#[test]
fn the_counter_shows_the_total_alone_when_the_selection_is_not_a_match() {
    let inputs = [bob_search(), typed("j")].concat();

    let status = status_after(&bob_on_rows_one_and_three(), 40, &inputs, &StatusContext::default());

    assert!(status.starts_with("/Bob  2  "), "{status}");
}

#[test]
fn the_counter_follows_the_selection_across_the_matches() {
    let inputs = [bob_search(), typed("n")].concat();

    let status = status_after(&bob_on_rows_one_and_three(), 40, &inputs, &StatusContext::default());

    assert!(status.starts_with("/Bob  2/2  "), "{status}");
}

#[test]
fn the_counter_groups_thousands_like_the_position() {
    let log = (0..1500)
        .map(|row| commit(&format!("{row:08x}"), "", "Ann", "same"))
        .collect::<Vec<_>>()
        .join("\n");

    let status = status_after(&log, 60, &searching("same"), &StatusContext::default());

    assert!(status.starts_with("/same  2/1,500"), "{status}");
}

#[test]
fn the_search_shares_the_line_with_the_repository_the_branch_and_the_position() {
    let status = status_after(&bob_on_rows_one_and_three(), 40, &bob_search(), &glog_main());

    assert_eq!(status, format!("/Bob  1/2{}glog   main   2/5 ", " ".repeat(13)));
}

#[test]
fn a_search_keeps_the_list_height() {
    let log = twelve_commits();
    let list = |buffer: &Buffer| (0..12).map(|y| row_text(buffer, y)).collect::<Vec<_>>();
    let before = draw_inputs(&log, 60, 12, &[]);

    let after = draw_inputs(&log, 60, 12, &searching("commit"));

    assert_eq!(after.area.height, before.area.height);
    assert_eq!(list(&before)[11], list(&after)[11]);
}

#[test]
fn the_total_with_an_ellipsis_stays_on_the_right_while_loading_during_a_search() {
    let buffer = draw_inputs_identified(
        &bob_on_rows_one_and_three(),
        40,
        5,
        &bob_search(),
        &Loading::Reading,
        &StatusContext::default(),
    );

    assert_eq!(last_row(&buffer), format!("/Bob  1/2{}2/5… ", " ".repeat(26)));
}

#[test]
fn a_search_started_while_loading_counts_each_match_once_after_two_batches() {
    let inputs = [
        bob_search(),
        vec![Input::Commits(commit("ffffffff", "", "Bob", "pushed one"))],
        vec![Input::Commits(commit("eeeeeeee", "", "Ann", "pushed two"))],
    ]
    .concat();

    let buffer = draw_inputs_identified(&bob_on_rows_one_and_three(), 40, 5, &inputs, &Loading::Reading, &StatusContext::default());

    assert!(last_row(&buffer).starts_with("/Bob  1/3  "), "{}", last_row(&buffer));
}

#[test]
fn the_failure_takes_the_place_of_the_search_on_the_left() {
    let failed = Loading::Failed("fatal: bad".to_string());

    let buffer = draw_inputs_identified(&bob_on_rows_one_and_three(), 40, 5, &bob_search(), &failed, &StatusContext::default());

    assert_eq!(last_row(&buffer), format!("fatal: bad{}2/5 ", " ".repeat(26)));
}

#[test]
fn the_search_input_takes_the_place_of_the_failure_while_typing() {
    let failed = Loading::Failed("fatal: bad".to_string());
    let typing = [typed("/"), typed("Bob")].concat();

    let buffer = draw_inputs_identified(&bob_on_rows_one_and_three(), 40, 5, &typing, &failed, &StatusContext::default());

    assert_eq!(last_row(&buffer), format!("/Bob{}1/5 ", " ".repeat(32)));
}

#[test]
fn ctrl_with_a_letter_other_than_c_adds_nothing_to_the_search_input() {
    let typing = [typed("/a"), ctrl('d', 1), ctrl('u', 1)].concat();

    let buffer = draw_inputs(&bob_on_rows_one_and_three(), 40, 5, &typing);

    assert_eq!(last_row(&buffer), format!("/a{}1/5 ", " ".repeat(34)));
}

#[test]
fn ctrl_d_and_ctrl_u_keep_the_same_half_page_during_a_search() {
    let log = twelve_commits();
    let ctrl = |key| Input::Key(KeyEvent::new(KeyCode::Char(key), KeyModifiers::CONTROL));
    let down = [searching("commit"), vec![ctrl('d')]].concat();
    let back = [down.clone(), vec![ctrl('u')]].concat();

    assert_eq!(highlighted_rows(&draw_inputs(&log, 60, 12, &down)), vec![7]);
    assert_eq!(highlighted_rows(&draw_inputs(&log, 60, 12, &back)), vec![1]);
}

#[test]
fn a_narrow_terminal_drops_the_repository_then_the_branch_before_the_query_shrinks() {
    let log = bob_on_rows_one_and_three();
    let identity = glog_main();
    let status = |width| status_after(&log, width, &bob_search(), &identity);

    assert_eq!(status(29), "/Bob  1/2  glog   main   2/5 ");
    assert_eq!(status(28), format!("/Bob  1/2{} main   2/5 ", " ".repeat(7)));
    assert_eq!(status(23), "/Bob  1/2   main   2/5 ");
    assert_eq!(status(22), format!("/Bob  1/2{}2/5 ", " ".repeat(9)));
    assert_eq!(status(15), "/Bob  1/2  2/5 ");
    assert_eq!(status(14), "/B…  1/2  2/5 ");
    assert_eq!(status(12), "…  1/2  2/5 ");
}

#[test]
fn an_abandoned_input_gives_the_left_back_to_the_previous_search() {
    let log = bob_on_rows_one_and_three();
    let abandoned = [bob_search(), typed("/Ann"), vec![press_key(KeyCode::Esc)]].concat();

    let status = status_after(&log, 40, &abandoned, &StatusContext::default());

    assert_eq!(status, status_after(&log, 40, &bob_search(), &StatusContext::default()));
}

#[test]
fn escape_outside_the_input_clears_the_search_and_empties_the_left_of_the_status_line() {
    let log = bob_on_rows_one_and_three();
    let cleared = [bob_search(), vec![press_key(KeyCode::Esc)]].concat();

    let buffer = draw_inputs_identified(&log, 40, 5, &cleared, &Loading::Done, &glog_main());

    assert_eq!(last_row(&buffer), format!("{}glog   main   2/5 ", " ".repeat(22)));
    assert_eq!(highlighted_rows(&buffer), vec![1]);
}

#[test]
fn n_and_capital_n_do_nothing_after_escape_cleared_the_search() {
    let log = bob_on_rows_one_and_three();
    let cleared = [bob_search(), vec![press_key(KeyCode::Esc)]].concat();

    let after = |keys: &str| draw_inputs(&log, 40, 5, &[cleared.clone(), typed(keys)].concat());

    assert_eq!(after("n"), after(""));
    assert_eq!(after("N"), after(""));
}

#[test]
fn escape_without_a_search_does_nothing() {
    let buffer = draw_inputs(&five_commits(), 40, 5, &[press_key(KeyCode::Esc)]);

    assert_eq!(buffer, draw(&five_commits(), 40, 5));
}

#[test]
fn a_query_that_finds_nothing_shows_no_match_in_red_after_the_query() {
    let inputs = [typed("jj"), searching("zzz")].concat();

    let buffer = draw_inputs(&five_commits(), 40, 5, &inputs);

    assert_eq!(last_row(&buffer), format!("/zzz  no match{}3/5 ", " ".repeat(22)));
    assert_eq!(buffer[(6, 5)].fg, RED);
    assert_eq!(buffer[(13, 5)].fg, RED);
    assert_eq!(buffer[(1, 5)].fg, TEXT);
    assert_eq!(highlighted_rows(&buffer), vec![2]);
}

fn marked_text(buffer: &Buffer, y: u16) -> String {
    (0..buffer.area.width)
        .filter(|&x| buffer[(x, y)].bg == YELLOW && buffer[(x, y)].fg == BASE)
        .map(|x| buffer[(x, y)].symbol().to_string())
        .collect()
}

fn underlined_text(buffer: &Buffer, y: u16) -> String {
    (0..buffer.area.width)
        .filter(|&x| buffer[(x, y)].modifier.contains(Modifier::UNDERLINED | Modifier::BOLD))
        .map(|x| buffer[(x, y)].symbol().to_string())
        .collect()
}

fn marked_rows(buffer: &Buffer) -> Vec<(u16, String)> {
    (0..buffer.area.height - 1)
        .map(|y| (y, marked_text(buffer, y)))
        .filter(|(_, text)| !text.is_empty())
        .collect()
}

fn parser_log() -> String {
    [
        commit("aaaaaaa1111", "", "Ann", "fix the parser"),
        commit("bbbbbbb2222", "", "Bob Marley", "add a test"),
        commit("ccccccc3333", "", "Cat", "tidy the code"),
    ]
    .join("\n")
}

#[test]
fn a_search_marks_the_matching_word_of_the_subject_in_dark_text_on_yellow() {
    let buffer = searched(&parser_log(), 3, "parser");

    assert_eq!(marked_rows(&buffer), vec![(0, "parser".to_string())]);
}

#[test]
fn a_search_marks_the_matching_part_of_the_author() {
    let buffer = searched(&parser_log(), 3, "marl");

    assert_eq!(marked_rows(&buffer), vec![(1, "Marl".to_string())]);
}

#[test]
fn a_search_marks_the_matching_part_of_the_short_hash() {
    let buffer = searched(&parser_log(), 3, "bbbb");

    assert_eq!(marked_rows(&buffer), vec![(1, "bbbb".to_string())]);
}

#[test]
fn the_marked_text_keeps_dark_on_yellow_on_the_selected_row() {
    let buffer = searched(&parser_log(), 3, "parser");

    assert_eq!(highlighted_rows(&buffer), vec![0]);
    assert_eq!(marked_text(&buffer, 0), "parser");
}

#[test]
fn the_marked_text_follows_the_case_rule_of_the_query() {
    let log = commit("aaaaaaa", "", "Ann", "bob and Bob");

    assert_eq!(marked_text(&searched(&log, 1, "bob"), 0), "bob");
    assert_eq!(marked_text(&searched(&log, 1, "Bob"), 0), "Bob");
}

#[test]
fn a_pasted_hash_longer_than_the_short_hash_marks_the_whole_short_hash() {
    let buffer = searched(&parser_log(), 3, "bbbbbbb2222");

    assert_eq!(marked_rows(&buffer), vec![(1, "bbbbbbb".to_string())]);
}

#[test]
fn a_match_in_the_cut_part_of_the_subject_or_the_author_marks_nothing() {
    let log = commit("aaaaaaa", "", "Alexandria Longname", "a long subject that ends with needle");

    assert_eq!(marked_rows(&draw_inputs(&log, 40, 1, &searching("needle"))), Vec::<(u16, String)>::new());
    assert_eq!(marked_rows(&draw_inputs(&log, 60, 1, &searching("name"))), Vec::<(u16, String)>::new());
}

#[test]
fn a_search_marks_the_matching_part_of_a_badge_with_bold_and_underline_keeping_its_colours() {
    let log = commit("aaaaaaa", "HEAD -> main, tag: v1.0", "Ann", "first");
    let buffer = searched(&log, 1, "ain");
    let x = (0..buffer.area.width)
        .find(|&x| buffer[(x, 0)].modifier.contains(Modifier::UNDERLINED))
        .unwrap();

    assert_eq!(underlined_text(&buffer, 0), "ain");
    assert_ne!(buffer[(x, 0)].bg, YELLOW);
    assert_eq!(buffer[(x, 0)].fg, BASE);
    assert_eq!(underlined_text(&searched(&log, 1, "v1"), 0), "v1");
}

#[test]
fn the_previous_marks_stay_during_a_new_input_and_after_escape_abandons_it() {
    let during = [searching("parser"), typed("/mar")].concat();
    let abandoned = [during.clone(), vec![press_key(KeyCode::Esc)]].concat();

    assert_eq!(marked_rows(&draw_inputs(&parser_log(), 60, 3, &during)), vec![(0, "parser".to_string())]);
    assert_eq!(
        marked_rows(&draw_inputs(&parser_log(), 60, 3, &abandoned)),
        vec![(0, "parser".to_string())]
    );
}

#[test]
fn escape_outside_the_input_clears_the_marks() {
    let inputs = [searching("parser"), vec![press_key(KeyCode::Esc)]].concat();

    assert_eq!(marked_rows(&draw_inputs(&parser_log(), 60, 3, &inputs)), Vec::<(u16, String)>::new());
}

fn arrived_bob() -> String {
    commit("9999999", "", "Bob", "arrived late")
}

#[test]
fn a_batch_with_a_match_turns_no_match_into_a_count_without_moving_the_selection() {
    let log = [commit("1111111", "", "Ann", "first"), commit("2222222", "", "Cat", "second")].join("\n");
    let inputs = [searching("Bob"), vec![Input::Commits(arrived_bob())]].concat();

    let buffer = draw_inputs(&log, 60, 3, &inputs);

    assert_eq!(last_row(&buffer), format!("/Bob  1{}1/3 ", " ".repeat(49)));
    assert_eq!(highlighted_rows(&buffer), vec![0]);
}

#[test]
fn the_counter_grows_when_a_batch_brings_more_matches() {
    let log = [commit("1111111", "", "Bob", "first"), commit("2222222", "", "Cat", "second")].join("\n");
    let inputs = [searching("Bob"), vec![Input::Commits(arrived_bob())]].concat();

    let buffer = draw_inputs(&log, 60, 3, &inputs);

    assert!(last_row(&buffer).starts_with("/Bob  1/2"));
}

#[test]
fn n_reaches_a_match_that_arrived_after_enter_and_it_is_highlighted() {
    let log = [commit("1111111", "", "Ann", "first"), commit("2222222", "", "Cat", "second")].join("\n");
    let inputs = [searching("Bob"), vec![Input::Commits(arrived_bob())], typed("n")].concat();

    let buffer = draw_inputs(&log, 60, 3, &inputs);

    assert_eq!(highlighted_rows(&buffer), vec![2]);
    assert!(last_row(&buffer).starts_with("/Bob  1/1"));
    assert_eq!(marked_text(&buffer, 2), "Bob");
}

#[test]
fn rows_already_scanned_keep_their_matches_when_a_batch_arrives() {
    let log = [commit("1111111", "", "Ann", "first"), commit("2222222", "", "Bob", "second")].join("\n");
    let inputs = [searching("Bob"), vec![Input::Commits(arrived_bob())]].concat();

    let buffer = draw_inputs(&log, 60, 3, &inputs);

    assert_eq!(highlighted_rows(&buffer), vec![1]);
    assert!(last_row(&buffer).starts_with("/Bob  1/2"));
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

#[test]
fn y_copies_the_full_hash_of_the_selected_commit_even_when_its_short_hash_is_shared() {
    assert_eq!(effects_after(&twins_log(), &typed("y")), vec![Effect::Copy(full_hash('1'))]);
    assert_eq!(effects_after(&twins_log(), &typed("jy")), vec![Effect::Copy(full_hash('2'))]);
}

#[test]
fn y_shows_the_notice_copied_with_the_short_hash_in_grey_on_the_left_of_the_status_line() {
    let buffer = draw_inputs(&twins_log(), 40, 5, &typed("jy"));

    assert_eq!(last_row(&buffer), format!("copied abcdef0{}2/2 ", " ".repeat(22)));
    for x in 0..14 {
        assert_eq!(buffer[(x, 5)].fg, OVERLAY_COLOR, "{x}");
    }
}

#[test]
fn the_next_key_clears_the_notice_then_does_its_effect() {
    let log = five_commits();
    let then_escape = [typed("y"), vec![press_key(KeyCode::Esc)]].concat();

    assert_eq!(draw_inputs(&log, 40, 5, &typed("yj")), draw_after(&log, 40, 5, "j"));
    assert_eq!(draw_inputs(&log, 40, 5, &then_escape), draw(&log, 40, 5));
    assert_eq!(effects_after(&log, &typed("yj")).len(), 1);
}

#[test]
fn y_is_a_character_of_the_query_during_the_input() {
    let log = twins_log();

    assert_eq!(effects_after(&log, &typed("/y")), Vec::new());
    assert!(last_row(&draw_inputs(&log, 40, 5, &typed("/y"))).starts_with("/y "));
    assert!(last_row(&draw_inputs(&log, 40, 5, &searching("y"))).starts_with("/y  no match"));
}

#[test]
fn ctrl_y_copies_nothing_and_shows_no_notice() {
    let ctrl_y = [Input::Key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL))];

    assert_eq!(effects_after(&twins_log(), &ctrl_y), Vec::new());
    assert_eq!(draw_inputs(&twins_log(), 40, 5, &ctrl_y), draw(&twins_log(), 40, 5));
}

#[test]
fn a_narrow_terminal_drops_the_repository_then_the_branch_before_the_notice_shrinks() {
    let log = twins_log();
    let identity = glog_main();
    let status = |width| status_after(&log, width, &typed("y"), &identity);

    assert_eq!(status(34), "copied abcdef0  glog   main   1/2 ");
    assert_eq!(status(33), format!("copied abcdef0{} main   1/2 ", " ".repeat(7)));
    assert_eq!(status(28), "copied abcdef0   main   1/2 ");
    assert_eq!(status(27), format!("copied abcdef0{}1/2 ", " ".repeat(9)));
    assert_eq!(status(20), "copied abcdef0  1/2 ");
    assert_eq!(status(19), "copied abcde…  1/2 ");
}

#[test]
fn the_notice_takes_the_place_of_the_search_until_the_next_key() {
    let log = bob_on_rows_one_and_three();
    let copied = [bob_search(), typed("y")].concat();
    let moved = [copied.clone(), typed("j")].concat();

    assert_eq!(
        status_after(&log, 40, &copied, &StatusContext::default()),
        format!("copied ddddddd{}2/5 ", " ".repeat(22))
    );
    assert!(status_after(&log, 40, &moved, &StatusContext::default()).starts_with("/Bob  2  "));
}

fn header_log() -> String {
    [
        line(&full_hash('1'), "", "", "1740800", "Bartholomew", "first subject"),
        line(&full_hash('2'), "", "", "790400", "Ann", "second subject"),
    ]
    .join("\n")
}

fn opened(keys: &str) -> Vec<Input> {
    [typed(keys), vec![press_key(KeyCode::Enter)]].concat()
}

fn text_from(buffer: &Buffer, y: u16, left: u16) -> String {
    let text: String = (left..buffer.area.width).map(|x| buffer[(x, y)].symbol().to_string()).collect();

    text.trim_end_matches('│').trim_end().to_string()
}

#[test]
fn enter_opens_the_detail_panel_with_the_subject_in_bold_then_the_author_the_short_date_and_the_hash_then_a_blank_line() {
    let buffer = draw_inputs(&header_log(), 100, 9, &[opened("j"), vec![show(&["diff"])]].concat());

    assert_eq!(text_from(&buffer, 1, 42), "second subject");
    assert_eq!(text_from(&buffer, 2, 42), format!("Ann · 14d · {}", full_hash('2')));
    assert_eq!(text_from(&buffer, 3, 42), "");
    assert_eq!(text_from(&buffer, 4, 42), "diff");
    assert_eq!(buffer[(42, 1)].fg, TEXT);
    assert!(buffer[(42, 1)].modifier.contains(Modifier::BOLD));
    assert_eq!(buffer[(42, 2)].fg, SUBTEXT);
    assert_eq!(buffer[(48, 2)].fg, OVERLAY_COLOR);
    assert!(!buffer[(42, 2)].modifier.contains(Modifier::BOLD));
}

#[test]
fn the_hash_under_the_subject_is_full_when_the_line_has_the_room_and_seven_characters_one_column_short() {
    let meta = format!("Ann · 14d · {}", full_hash('2'));
    let width = u16::try_from(meta.chars().count()).unwrap();

    let roomy = draw_inputs(&header_log(), width, 9, &opened("j"));
    let narrow = draw_inputs(&header_log(), width - 1, 9, &opened("j"));

    assert_eq!(text_from(&roomy, 2, 0), meta);
    assert_eq!(text_from(&narrow, 2, 0), "Ann · 14d · abcdef0");
}

#[test]
fn an_author_that_leaves_no_room_for_the_short_hash_ends_with_an_ellipsis() {
    let meta_of = |author: &str| {
        let log = line(&full_hash('1'), "", "", "1740800", author, "subject");

        text_from(&draw_inputs(&log, 100, 9, &opened("")), 2, 42)
    };

    assert_eq!(meta_of(&"a".repeat(41)), format!("{} · 3d · abcdef0", "a".repeat(41)));
    assert_eq!(meta_of(&"a".repeat(42)), format!("{}… · 3d · abcdef0", "a".repeat(40)));
}

fn subject_log(subject: &str) -> String {
    line(&full_hash('1'), "", "", "1740800", "Ann", subject)
}

fn header_of(subject: &str) -> [String; 4] {
    let buffer = draw_inputs(&subject_log(subject), 100, 9, &opened(""));

    [1, 2, 3, 4].map(|y| text_from(&buffer, y, 42))
}

#[test]
fn a_subject_too_wide_for_one_line_goes_on_a_second_one_broken_between_words_both_in_bold() {
    let (first, second) = ("a".repeat(30), "b".repeat(30));
    let subject = format!("{first} {second}");

    let buffer = draw_inputs(&subject_log(&subject), 100, 9, &opened(""));

    assert_eq!(text_from(&buffer, 1, 42), first);
    assert_eq!(text_from(&buffer, 2, 42), second);
    assert!(text_from(&buffer, 3, 42).starts_with("Ann · 3d · "));
    assert_eq!(text_from(&buffer, 4, 42), "");
    assert!(buffer[(42, 2)].modifier.contains(Modifier::BOLD));
}

#[test]
fn a_subject_as_wide_as_the_panel_stays_on_one_line() {
    let subject = "a".repeat(56);

    let [first, second, ..] = header_of(&subject);

    assert_eq!(first, subject);
    assert!(second.starts_with("Ann · "));
}

#[test]
fn a_subject_too_wide_for_two_lines_ends_its_second_one_with_an_ellipsis() {
    let (first, second) = ("a".repeat(30), "b".repeat(30));

    let [top, bottom, meta, _] = header_of(&format!("{first} {second} {}", "c".repeat(30)));

    assert_eq!(top, first);
    assert_eq!(bottom, format!("{second} {}…", "c".repeat(24)));
    assert!(meta.starts_with("Ann · "));
}

#[test]
fn a_word_wider_than_the_panel_is_cut_at_its_edge() {
    let [first, second, ..] = header_of(&"a".repeat(130));

    assert_eq!(first, "a".repeat(56));
    assert_eq!(second, format!("{}…", "a".repeat(55)));
}

#[test]
fn a_word_of_accented_characters_is_cut_at_the_panel_edge_by_columns_not_bytes() {
    let [first, second, ..] = header_of(&"é".repeat(130));

    assert_eq!(first, "é".repeat(56));
    assert_eq!(second, format!("{}…", "é".repeat(55)));
}

#[test]
fn a_space_just_past_the_panel_edge_breaks_the_line_there() {
    let [first, second, ..] = header_of(&format!("{} tail", "a".repeat(56)));

    assert_eq!(first, "a".repeat(56));
    assert_eq!(second, "tail");
}

#[test]
fn a_double_space_at_the_cut_leaves_no_space_before_the_second_line() {
    let [first, second, ..] = header_of(&format!("{}  tail", "a".repeat(56)));

    assert_eq!(first, "a".repeat(56));
    assert_eq!(second, "tail");
}

#[test]
fn capital_g_reaches_the_last_line_of_the_diff_under_a_subject_of_one_or_two_lines() {
    let lines = numbered(30);
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let inputs = [opened(""), vec![show(&lines)], typed("G")].concat();

    let one = draw_inputs(&subject_log("short"), 100, 16, &inputs);
    let two = draw_inputs(&subject_log(&"a".repeat(70)), 100, 16, &inputs);

    assert_eq!(text_from(&one, 4, 42), "line 20");
    assert_eq!(text_from(&one, 14, 42), "line 30");
    assert_eq!(text_from(&two, 4, 42), "");
    assert_eq!(text_from(&two, 5, 42), "line 21");
    assert_eq!(text_from(&two, 14, 42), "line 30");
}

const MANTLE: Color = Color::Rgb(0x18, 0x18, 0x25);

fn mantle_columns(buffer: &Buffer, y: u16) -> Vec<u16> {
    (0..buffer.area.width).filter(|&x| buffer[(x, y)].bg == MANTLE).collect()
}

#[test]
fn the_panel_covers_the_right_sixty_percent_of_the_list_over_a_list_drawn_as_without_panel() {
    for (width, left) in [(100, 40), (200, 80)] {
        let without = draw_inputs(&five_commits(), width, 5, &typed("j"));
        let with = draw_inputs(&five_commits(), width, 5, &opened("j"));

        for y in 0..5 {
            assert_eq!(mantle_columns(&with, y), (left..width).collect::<Vec<u16>>(), "{width} {y}");
            for x in 0..left {
                assert_eq!(with[(x, y)], without[(x, y)], "{width} {x} {y}");
            }
        }
    }
}

#[test]
fn under_a_hundred_columns_the_panel_covers_the_whole_list_without_frame_between_two_blank_rows() {
    let lines = numbered(20);
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let buffer = draw_inputs(&header_log(), 99, 9, &[opened("j"), vec![show(&lines)]].concat());

    for y in 0..9 {
        assert_eq!(mantle_columns(&buffer, y), (0..99).collect::<Vec<u16>>(), "{y}");
    }
    assert_eq!(text_from(&buffer, 0, 0), "");
    assert_eq!(text_from(&buffer, 1, 0), "second subject");
    assert_eq!(text_from(&buffer, 7, 0), "line 4");
    assert_eq!(text_from(&buffer, 8, 0), "");
}

#[test]
fn the_status_line_stays_visible_and_unchanged_under_the_panel() {
    let identity = glog_main();
    let inputs = |keys: Vec<Input>| [bob_search(), keys].concat();

    for width in [60, 100] {
        let without = draw_inputs_identified(&bob_on_rows_one_and_three(), width, 5, &inputs(typed("j")), &Loading::Reading, &identity);
        let with = draw_inputs_identified(&bob_on_rows_one_and_three(), width, 5, &inputs(opened("j")), &Loading::Reading, &identity);

        for x in 0..width {
            assert_eq!(with[(x, 5)], without[(x, 5)], "{width} {x}");
        }
    }
}

#[test]
fn the_panel_opens_in_a_thin_rounded_surface1_frame_with_one_blank_column_on_each_side() {
    let buffer = draw_inputs(&header_log(), 100, 9, &opened(""));
    let row = |y: u16| (40..100).map(|x| buffer[(x, y)].symbol().to_string()).collect::<String>();

    assert_eq!(row(0), format!("╭{}╮", "─".repeat(58)));
    assert_eq!(row(1), format!("│ {:<56} │", "first subject"));
    assert_eq!(row(2), format!("│ {:<56} │", "Bartholomew · 3d · abcdef0"));
    assert_eq!(row(7), format!("│ {} │", " ".repeat(56)));
    assert_eq!(row(8), format!("╰{}╯", "─".repeat(58)));
    for (x, y) in [(40, 0), (70, 0), (99, 0), (40, 4), (99, 4), (40, 8), (99, 8)] {
        assert_eq!(buffer[(x, y)].fg, SURFACE1, "{x} {y}");
    }
    for y in 0..9 {
        assert_eq!(mantle_columns(&buffer, y), (40..100).collect::<Vec<u16>>(), "{y}");
    }
}

#[test]
fn the_panel_opens_while_the_history_is_still_loading() {
    let buffer = draw_inputs_identified(&header_log(), 100, 5, &opened("j"), &Loading::Reading, &StatusContext::default());

    assert_eq!(text_from(&buffer, 1, 42), "second subject");
    assert!(last_row(&buffer).ends_with("2/2… "));
}

#[test]
fn enter_during_a_search_input_runs_the_search_and_opens_no_panel() {
    let buffer = draw_inputs(&five_commits(), 100, 5, &searching("commit c"));

    assert_eq!(highlighted_rows(&buffer), vec![2]);
    for y in 0..6 {
        assert_eq!(mantle_columns(&buffer, y), Vec::<u16>::new(), "{y}");
    }
}

#[test]
fn enter_closes_the_open_panel() {
    let without = draw_inputs(&five_commits(), 100, 5, &typed("j"));
    let closed = draw_inputs(&five_commits(), 100, 5, &[opened("j"), vec![press_key(KeyCode::Enter)]].concat());

    assert_eq!(closed, without);
}

#[test]
fn enter_during_a_search_input_with_the_panel_open_runs_the_search_and_keeps_the_panel_open() {
    let buffer = draw_inputs(&five_commits(), 100, 5, &[opened(""), searching("commit c")].concat());

    assert_eq!(highlighted_rows(&buffer), vec![2]);
    for y in 0..5 {
        assert_eq!(mantle_columns(&buffer, y), (40..100).collect::<Vec<u16>>(), "{y}");
    }
}

#[test]
fn escape_closes_the_open_panel() {
    let without = draw_inputs(&five_commits(), 100, 5, &typed("j"));
    let closed = draw_inputs(&five_commits(), 100, 5, &[opened("j"), vec![press_key(KeyCode::Esc)]].concat());

    assert_eq!(closed, without);
}

#[test]
fn escape_with_the_panel_open_keeps_the_active_search_and_the_next_escape_clears_it() {
    let log = bob_on_rows_one_and_three();
    let closed = [bob_search(), opened(""), vec![press_key(KeyCode::Esc)]].concat();
    let cleared = [closed.clone(), vec![press_key(KeyCode::Esc)]].concat();

    assert_eq!(draw_inputs(&log, 100, 5, &closed), draw_inputs(&log, 100, 5, &bob_search()));
    assert_eq!(
        draw_inputs(&log, 100, 5, &cleared),
        draw_inputs(&log, 100, 5, &[bob_search(), vec![press_key(KeyCode::Esc)]].concat())
    );
}

#[test]
fn escape_during_a_search_input_with_the_panel_open_closes_the_input_and_keeps_the_panel_and_the_search() {
    let log = bob_on_rows_one_and_three();
    let open = [bob_search(), opened("")].concat();
    let abandoned = [open.clone(), typed("/Ann"), vec![press_key(KeyCode::Esc)]].concat();

    assert_eq!(draw_inputs(&log, 100, 5, &abandoned), draw_inputs(&log, 100, 5, &open));
}

#[test]
fn y_with_the_panel_open_copies_the_full_hash_of_the_selected_commit_and_shows_the_notice() {
    let inputs = [opened("j"), typed("y")].concat();

    assert_eq!(
        effects_after(&twins_log(), &inputs),
        vec![Effect::Show(full_hash('2')), Effect::Copy(full_hash('2'))]
    );
    assert!(last_row(&draw_inputs(&twins_log(), 100, 5, &inputs)).starts_with("copied abcdef0 "));
}

#[test]
fn y_with_the_panel_open_is_a_character_of_the_query_during_the_input() {
    let inputs = [opened(""), typed("/y")].concat();

    assert_eq!(effects_after(&twins_log(), &inputs), vec![Effect::Show(full_hash('1'))]);
    assert!(last_row(&draw_inputs(&twins_log(), 100, 5, &inputs)).starts_with("/y "));
}

#[test]
fn enter_asks_for_the_git_show_of_the_selected_commit_by_its_full_hash() {
    assert_eq!(effects_after(&twins_log(), &opened("j")), vec![Effect::Show(full_hash('2'))]);
}

#[test]
fn closing_the_panel_asks_to_stop_the_git_show_by_enter_or_escape() {
    let by_enter = [opened(""), vec![press_key(KeyCode::Enter)]].concat();
    let by_escape = [opened(""), vec![press_key(KeyCode::Esc)]].concat();

    assert_eq!(
        effects_after(&twins_log(), &by_enter),
        vec![Effect::Show(full_hash('1')), Effect::StopShow]
    );
    assert_eq!(
        effects_after(&twins_log(), &by_escape),
        vec![Effect::Show(full_hash('1')), Effect::StopShow]
    );
}

#[test]
fn reopening_the_panel_on_another_commit_asks_for_its_own_git_show() {
    let inputs = [opened(""), vec![press_key(KeyCode::Enter)], typed("j"), vec![press_key(KeyCode::Enter)]].concat();

    assert_eq!(
        effects_after(&twins_log(), &inputs),
        vec![Effect::Show(full_hash('1')), Effect::StopShow, Effect::Show(full_hash('2'))]
    );
}

#[test]
fn enter_in_a_search_input_asks_for_no_git_show() {
    assert_eq!(effects_after(&twins_log(), &searching("abc")), Vec::new());
}

fn show(lines: &[&str]) -> Input {
    Input::Show(Shown::Lines(lines.iter().map(|text| (*text).to_string()).collect()))
}

fn show_done() -> Input {
    Input::Show(Shown::Done)
}

fn show_failed(message: &str) -> Input {
    Input::Show(Shown::Failed(message.to_string()))
}

fn panel_with(lines: &[&str]) -> Buffer {
    draw_inputs(&header_log(), 100, 16, &[opened("j"), vec![show(lines)]].concat())
}

#[test]
fn the_diff_goes_under_the_header_body_first_then_the_files_then_the_patch() {
    let buffer = panel_with(&[
        "body text",
        "\0",
        "",
        "1\t0\tf.txt",
        "",
        "diff --git a/f.txt b/f.txt",
        "@@ -0,0 +1 @@",
        "+one",
    ]);

    assert_eq!(text_from(&buffer, 1, 42), "second subject");
    assert_eq!(text_from(&buffer, 3, 42), "");
    assert_eq!(text_from(&buffer, 4, 42), "body text");
    assert_eq!(text_from(&buffer, 5, 42), "");
    assert_eq!(text_from(&buffer, 6, 42), "1 file  +1");
    assert_eq!(text_from(&buffer, 7, 42), "  f.txt  +1");
    assert_eq!(text_from(&buffer, 8, 42), "");
    assert_eq!(text_from(&buffer, 9, 42), banner("f.txt", "+1"));
    assert_eq!(text_from(&buffer, 11, 42), "  1 +one");
    assert_eq!(buffer[(42, 4)].fg, TEXT);
    assert_eq!(buffer[(42, 4)].bg, MANTLE);
}

#[test]
fn added_lines_are_green_removed_red_hunks_blue_and_context_subtext_on_the_panel_background() {
    let buffer = panel_with(&[
        "\0",
        "diff --git a/f b/f",
        "index 1..2 100644",
        "--- a/f",
        "+++ b/f",
        "@@ -1,2 +1,2 @@ fn f",
        " same",
        "-old",
        "+new",
    ]);

    assert_eq!(buffer[(48, 6)].fg, BLUE);
    assert_eq!(buffer[(46, 7)].fg, SUBTEXT);
    assert_eq!(buffer[(46, 8)].fg, RED);
    assert_eq!(buffer[(46, 9)].fg, GREEN);
    for y in [4, 6, 7] {
        assert_eq!(buffer[(42, y)].bg, MANTLE, "{y}");
    }
}

const ADDED_BG: Color = Color::Rgb(0x1f, 0x2f, 0x2b);
const REMOVED_BG: Color = Color::Rgb(0x35, 0x21, 0x2e);

/// Whether the 56 columns inside the frame of the panel have this background on row `y`, and the blank column on each side keeps the panel's.
fn is_filled(buffer: &Buffer, y: u16, background: Color) -> bool {
    (42..98).all(|x| buffer[(x, y)].bg == background) && [41, 98].iter().all(|&x| buffer[(x, y)].bg == MANTLE)
}

#[test]
fn a_crlf_line_fills_the_inner_width_with_its_background() {
    let buffer = panel_with(&["\0", "diff --git a/f b/f", "@@ -0,0 +1 @@", "+crlf\r"]);

    assert!(is_filled(&buffer, 7, ADDED_BG));
}

#[test]
fn added_and_removed_lines_fill_the_inner_width_with_a_dark_background() {
    let wide = format!("+{}", "字".repeat(40));
    let buffer = panel_with(&["\0", "diff --git a/f b/f", "@@ -1 +1,2 @@", "-old", "+new", &wide]);

    assert!(is_filled(&buffer, 7, REMOVED_BG));
    assert!(is_filled(&buffer, 8, ADDED_BG));
    // The terminal paints the second cell of a wide character with the first one's style, not the buffer's.
    assert_eq!(buffer[(97, 9)].bg, ADDED_BG);
    assert_eq!(buffer[(46, 7)].fg, RED);
    assert_eq!(buffer[(46, 8)].fg, GREEN);
}

#[test]
fn h_and_l_keep_the_background_on_the_whole_width() {
    let long = format!("+{}", alphabet(80));
    let lines = ["\0", "diff --git a/f b/f", "@@ -0,0 +1,2 @@", "+x", &long];

    let buffer = draw_inputs(&header_log(), 100, 16, &[opened("j"), vec![show(&lines)], typed("lll")].concat());

    assert!(is_filled(&buffer, 7, ADDED_BG));
}

#[test]
fn h_and_l_leave_the_numbers_and_the_signs_in_place() {
    let code = alphabet(80);
    let added = format!("+{code}");
    let merged = format!(" +{code}");
    let lines = [
        "\0",
        "diff --git a/f b/f",
        "@@ -0,0 +1 @@",
        &added,
        "diff --cc g",
        "@@@ -1 -1 +1 @@@",
        &merged,
    ];

    let buffer = draw_inputs(&header_log(), 100, 16, &[opened("j"), vec![show(&lines)], typed("l")].concat());

    assert_eq!(text_from(&buffer, 7, 42), format!("  1 +{}", &code[4..55]));
    assert_eq!(text_from(&buffer, 11, 42), format!("  1  +{}", &code[4..54]));
}

#[test]
fn h_and_l_leave_the_lines_that_are_not_code_in_place() {
    let words = alphabet(50);
    let hunk = format!("@@ -1 +1 @@ {words}");
    let remark = format!("\\ {words}");
    let code = format!("+{}", alphabet(80));
    let lines = [&words, "\0", "diff --git a/f b/f", &hunk, &code, &remark];
    let inputs = [opened("j"), vec![show(&lines), show_failed(&words)], typed("llllll")].concat();

    let buffer = draw_inputs(&header_log(), 100, 16, &inputs);

    assert_eq!(text_from(&buffer, 4, 42), words);
    assert_eq!(text_from(&buffer, 7, 42), format!("  ⋯   {words}"));
    assert_eq!(text_from(&buffer, 8, 42), format!("  1 +{}", &alphabet(80)[24..75]));
    assert_eq!(text_from(&buffer, 9, 42), format!("    \\ {words}"));
    assert_eq!(text_from(&buffer, 10, 42), words);
}

#[test]
fn a_context_line_starting_with_a_bullet_keeps_the_context_colour() {
    let buffer = panel_with(&["\0", "diff --git a/f b/f", "@@ -1,2 +1,2 @@", " - item", " + item"]);

    assert_eq!(buffer[(46, 7)].fg, SUBTEXT);
    assert_eq!(buffer[(46, 8)].fg, SUBTEXT);
}

#[test]
fn a_removed_line_that_looks_like_a_file_header_is_red_inside_a_hunk() {
    let buffer = panel_with(&["\0", "diff --git a/f b/f", "@@ -1 +1 @@", "--- old", "+++ new"]);

    assert_eq!(buffer[(46, 7)].fg, RED);
    assert_eq!(buffer[(46, 8)].fg, GREEN);
}

#[test]
fn a_second_file_opens_its_own_banner_and_its_header_lines_are_hidden() {
    let buffer = panel_with(&["\0", "diff --git a/f b/f", "@@ -1 +1 @@", "+x", "diff --git a/g b/g", "--- a/g"]);

    assert_eq!(text_from(&buffer, 8, 42), "");
    assert_eq!(text_from(&buffer, 9, 42), " g");
    assert_eq!(text_from(&buffer, 10, 42), "");
}

#[test]
fn the_combined_diff_of_a_merge_colours_a_line_added_in_either_column() {
    let buffer = panel_with(&[
        "\0",
        "diff --cc f",
        "@@@ -1,1 -1,1 +1,1 @@@ fn f",
        " +added by one",
        "+ added by two",
        "- removed",
        " -removed too",
        "  same",
        "  - item",
    ]);

    assert_eq!(buffer[(48, 6)].fg, BLUE);
    assert_eq!(buffer[(46, 7)].fg, GREEN);
    assert_eq!(buffer[(46, 8)].fg, GREEN);
    assert_eq!(buffer[(46, 9)].fg, RED);
    assert_eq!(buffer[(46, 10)].fg, RED);
    assert_eq!(buffer[(46, 11)].fg, SUBTEXT);
    assert_eq!(buffer[(46, 12)].fg, SUBTEXT);
    assert!(is_filled(&buffer, 7, ADDED_BG));
    assert!(is_filled(&buffer, 8, ADDED_BG));
    assert!(is_filled(&buffer, 9, REMOVED_BG));
    assert!(is_filled(&buffer, 10, REMOVED_BG));
    assert!(is_filled(&buffer, 11, MANTLE));
    assert_eq!(text_from(&buffer, 8, 42), "  2 + added by two");
}

#[test]
fn the_lines_that_are_not_code_have_no_background() {
    let buffer = panel_with(&[
        "\0",
        "diff --git a/f b/f",
        "@@ -1 +1 @@",
        "+new",
        "\\ No newline at end of file",
        "diff truncated at 10,000 lines",
    ]);

    assert!(is_filled(&buffer, 8, MANTLE));
    assert!(is_filled(&buffer, 9, MANTLE));
}

fn rows_from(buffer: &Buffer, first: u16, last: u16) -> Vec<String> {
    (first..=last).map(|y| text_from(buffer, y, 42)).collect()
}

#[test]
fn each_line_of_code_has_its_old_number_when_removed_and_its_new_one_otherwise() {
    let buffer = panel_with(&[
        "\0",
        "diff --git a/f b/f",
        "@@ -9,3 +41,3 @@ fn main() {",
        " same",
        "-old",
        "+new",
        " last",
    ]);

    assert_eq!(rows_from(&buffer, 7, 10), [" 41  same", " 10 -old", " 42 +new", " 43  last"]);
    assert_eq!(buffer[(43, 8)].fg, OVERLAY_COLOR);
    assert!(is_filled(&buffer, 8, REMOVED_BG));
    assert!(is_filled(&buffer, 9, ADDED_BG));
}

#[test]
fn a_hunk_line_is_a_midline_ellipsis_followed_by_the_function_git_names_or_alone() {
    let buffer = panel_with(&[
        "\0",
        "diff --git a/f b/f",
        "@@ -9 +9 @@ fn from_column(text: &str) {",
        " a",
        "@@ -20,0 +21 @@",
        "+b",
    ]);

    assert_eq!(
        rows_from(&buffer, 6, 9),
        ["  ⋯   fn from_column(text: &str) {", "  9  a", "  ⋯", " 21 +b"]
    );
    assert_eq!(colour_of(&buffer, 6, "⋯"), OVERLAY_COLOR);
    assert_eq!(colour_of(&buffer, 6, "fn"), BLUE);
}

#[test]
fn in_a_combined_diff_only_the_lines_of_the_result_have_a_number() {
    let buffer = panel_with(&[
        "\0",
        "diff --cc f",
        "@@@ -1,2 -1,2 +7,3 @@@ fn merged",
        "  same",
        "- removed",
        " -removed too",
        " +added",
        "++both",
    ]);

    assert_eq!(
        rows_from(&buffer, 6, 11),
        [
            "  ⋯   fn merged",
            "  7   same",
            "    - removed",
            "     -removed too",
            "  8  +added",
            "  9 ++both"
        ]
    );
}

#[test]
fn the_lines_that_are_not_code_have_no_number_and_shift_none() {
    let buffer = panel_with(&[
        "\0",
        "diff --git a/f b/f",
        "@@ -1 +1,2 @@",
        "-old",
        "\\ No newline at end of file",
        "+new",
        "",
        "diff truncated at 10,000 lines",
    ]);

    assert_eq!(
        rows_from(&buffer, 7, 11),
        [
            "  1 -old",
            "    \\ No newline at end of file",
            "  1 +new",
            "  2",
            "    diff truncated at 10,000 lines"
        ]
    );
}

#[test]
fn the_number_column_widens_to_the_largest_number_received() {
    let inputs = [
        opened("j"),
        vec![show(&["\0", "diff --git a/f b/f", "@@ -1 +1 @@", "+a"])],
        vec![show(&["@@ -999,2 +5 @@", "-b", "-c"])],
    ]
    .concat();

    let buffer = draw_inputs(&header_log(), 100, 16, &inputs);

    assert_eq!(rows_from(&buffer, 6, 10), ["   ⋯", "   1 +a", "   ⋯", " 999 -b", "1000 -c"]);
}

#[test]
fn a_line_wider_than_the_panel_is_cut_without_wrapping() {
    let long = format!("+{}", "x".repeat(80));
    let buffer = panel_with(&["diff --git a/f b/f", "@@ -0,0 +1 @@", &long, "+next"]);

    assert_eq!(text_from(&buffer, 6, 42), format!("+{}", "x".repeat(55)));
    assert_eq!(text_from(&buffer, 7, 42), "+next");
}

#[test]
fn a_tab_fills_the_cells_up_to_the_next_multiple_of_four() {
    let buffer = panel_with(&["+\tx", "+ab\tx", "+abcd\tx", "\u{e9}\tx"]);

    assert_eq!(text_from(&buffer, 4, 42), "+   x");
    assert_eq!(text_from(&buffer, 5, 42), "+ab x");
    assert_eq!(text_from(&buffer, 6, 42), "+abcd   x");
    assert_eq!(text_from(&buffer, 7, 42), "\u{e9}   x");
}

#[test]
fn two_tabs_on_one_line_each_fill_up_to_the_next_multiple_of_four() {
    let buffer = panel_with(&["+\tx\ty"]);

    assert_eq!(text_from(&buffer, 4, 42), "+   x   y");
}

#[test]
fn an_invisible_format_character_in_a_diff_line_is_drawn_as_its_code_point() {
    let buffer = panel_with(&["+admin\u{202e} \u{2066}x", "+zw\u{200b}sp", "+bom\u{feff}"]);

    assert_eq!(text_from(&buffer, 4, 42), "+admin<U+202E> <U+2066>x");
    assert_eq!(text_from(&buffer, 5, 42), "+zw<U+200B>sp");
    assert_eq!(text_from(&buffer, 6, 42), "+bom<U+FEFF>");
}

#[test]
fn a_zero_width_joiner_in_a_diff_line_keeps_a_composed_emoji_whole() {
    let buffer = panel_with(&["+\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}"]);

    let drawn: String = (42..60).map(|x| buffer[(x, 4)].symbol().to_string()).collect();

    assert!(drawn.contains("\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}"));
    assert!(!drawn.contains("<U+200D>"));
}

#[test]
fn l_replaces_a_wide_character_cut_in_two_by_a_space() {
    let line = format!("+abc\u{5c71}\u{2026}{}", "x".repeat(70));
    let lines = ["\0", "diff --git a/f b/f", "@@ -0,0 +1 @@", &line];
    let buffer = draw_inputs(&header_log(), 100, 16, &[opened("j"), vec![show(&lines)], typed("l")].concat());

    assert_eq!(text_from(&buffer, 7, 42), format!("  1 + \u{2026}{}", "x".repeat(49)));
}

#[test]
fn lines_arriving_in_several_batches_are_appended_in_order() {
    let inputs = [opened("j"), vec![show(&["first"]), show(&["second", "third"]), show_done()]].concat();

    let buffer = draw_inputs(&header_log(), 100, 16, &inputs);

    assert_eq!(text_from(&buffer, 4, 42), "first");
    assert_eq!(text_from(&buffer, 5, 42), "second");
    assert_eq!(text_from(&buffer, 6, 42), "third");
}

#[test]
fn a_failure_of_git_show_is_written_in_red_under_the_header_that_stays() {
    let inputs = [opened("j"), vec![show_failed("fatal: bad object abc\nsecond line")]].concat();

    let buffer = draw_inputs(&header_log(), 100, 16, &inputs);

    assert_eq!(text_from(&buffer, 1, 42), "second subject");
    assert_eq!(text_from(&buffer, 2, 42), format!("Ann · 14d · {}", full_hash('2')));
    assert_eq!(text_from(&buffer, 4, 42), "fatal: bad object abc");
    assert_eq!(text_from(&buffer, 5, 42), "second line");
    assert_eq!(buffer[(42, 4)].fg, RED);
    assert_eq!(buffer[(42, 5)].fg, RED);
}

fn wide_failure() -> Vec<Input> {
    let message = format!("{} {} {}\nend", "a".repeat(30), "b".repeat(30), "c".repeat(60));

    vec![show_failed(&message)]
}

#[test]
fn a_failure_wider_than_the_panel_goes_on_as_many_lines_as_it_needs_broken_between_words() {
    let buffer = draw_inputs(&header_log(), 100, 16, &[opened("j"), wide_failure()].concat());

    let texts = [4, 5, 6, 7, 8, 9].map(|y| text_from(&buffer, y, 42));

    assert_eq!(
        texts,
        [
            "a".repeat(30),
            "b".repeat(30),
            "c".repeat(56),
            "c".repeat(4),
            "end".to_string(),
            String::new()
        ]
    );
    assert_eq!(buffer[(42, 7)].fg, RED);
}

#[test]
fn capital_g_reaches_the_end_of_a_failure_wider_than_the_panel_and_a_wider_terminal_brings_its_start_back() {
    let bottom = [opened("j"), wide_failure(), typed("G")].concat();
    let grown = [bottom.clone(), vec![Input::Resize(250, 9)]].concat();

    let short = draw_inputs(&header_log(), 100, 9, &bottom);
    let wide = draw_inputs(&header_log(), 100, 9, &grown);

    assert_eq!(text_from(&short, 4, 42), "b".repeat(30));
    assert_eq!(text_from(&short, 7, 42), "end");
    assert!(text_from(&wide, 4, 102).starts_with("aaa"));
    assert_eq!(text_from(&wide, 5, 102), "end");
}

#[test]
fn lines_past_the_bottom_of_the_panel_are_not_drawn() {
    let buffer = draw_inputs(&header_log(), 100, 9, &[opened("j"), vec![show(&["a", "b", "c", "d", "e"])]].concat());

    assert_eq!(text_from(&buffer, 4, 42), "a");
    assert_eq!(text_from(&buffer, 7, 42), "d");
    assert_eq!(row_text(&buffer, 8).chars().skip(40).collect::<String>(), format!("╰{}╯", "─".repeat(58)));
}

#[test]
fn lines_received_with_no_panel_open_change_nothing() {
    let without = draw_inputs(&header_log(), 100, 5, &typed("j"));
    let with = draw_inputs(&header_log(), 100, 5, &[typed("j"), vec![show(&["a"])]].concat());

    assert_eq!(with, without);
}

fn elapsed(milliseconds: u64) -> Input {
    Input::Elapsed(Duration::from_millis(milliseconds))
}

fn enter() -> Input {
    press_key(KeyCode::Enter)
}

#[test]
fn the_panel_starts_hidden_at_the_right_edge_when_it_opens() {
    let buffer = draw_inputs(&five_commits(), 100, 5, &[enter(), elapsed(0)]);

    for y in 0..5 {
        assert_eq!(mantle_columns(&buffer, y), Vec::<u16>::new(), "{y}");
    }
}

#[test]
fn the_panel_slides_in_from_the_right_edge_by_its_left_edge_only() {
    let without = draw_inputs(&five_commits(), 100, 5, &[]);
    let halfway = draw_inputs(&five_commits(), 100, 5, &[enter(), elapsed(60)]);

    for y in 0..5 {
        assert_eq!(mantle_columns(&halfway, y), (70..100).collect::<Vec<u16>>(), "{y}");
        for x in 0..70 {
            assert_eq!(halfway[(x, y)], without[(x, y)], "{x} {y}");
        }
    }
    assert_eq!(text_from(&halfway, 1, 72), "commit e");
}

#[test]
fn the_frame_slides_with_the_panel_its_right_side_past_the_edge_until_it_is_fully_open() {
    let halfway = draw_inputs(&header_log(), 100, 5, &[enter(), elapsed(60)]);
    let row = |y: u16| (70..100).map(|x| halfway[(x, y)].symbol().to_string()).collect::<String>();

    assert_eq!(row(0), format!("╭{}", "─".repeat(29)));
    assert_eq!(row(1), format!("│ {:<28}", "first subject"));
    assert_eq!(row(4), format!("╰{}", "─".repeat(29)));
}

#[test]
fn the_panel_position_depends_only_on_the_time_elapsed_whatever_the_frames_between() {
    let in_one_step = draw_inputs(&five_commits(), 100, 5, &[enter(), elapsed(90)]);
    let in_three_steps = draw_inputs(&five_commits(), 100, 5, &[enter(), elapsed(30), elapsed(30), elapsed(30)]);

    assert_eq!(in_one_step, in_three_steps);
}

#[test]
fn the_panel_is_fully_open_once_the_effect_lasts_a_hundred_and_twenty_milliseconds() {
    let buffer = draw_inputs(&five_commits(), 100, 5, &[enter(), elapsed(120)]);

    for y in 0..5 {
        assert_eq!(mantle_columns(&buffer, y), (40..100).collect::<Vec<u16>>(), "{y}");
    }
}

#[test]
fn the_panel_slides_back_to_the_right_edge_when_it_closes_and_is_still_drawn_meanwhile() {
    let halfway = draw_inputs(&five_commits(), 100, 5, &[enter(), elapsed(120), enter(), elapsed(60)]);
    let gone = draw_inputs(&five_commits(), 100, 5, &[enter(), elapsed(120), enter(), elapsed(120)]);

    for y in 0..5 {
        assert_eq!(mantle_columns(&halfway, y), (70..100).collect::<Vec<u16>>(), "{y}");
        assert_eq!(mantle_columns(&gone, y), Vec::<u16>::new(), "{y}");
    }
    assert_eq!(text_from(&halfway, 1, 72), "commit e");
}

#[test]
fn opening_asks_for_the_git_show_at_once_and_closing_asks_to_stop_it_while_the_panel_is_still_drawn() {
    assert_eq!(effects_after(&twins_log(), &[enter(), elapsed(0)]), vec![Effect::Show(full_hash('1'))]);
    assert_eq!(
        effects_after(&twins_log(), &[enter(), elapsed(120), enter(), elapsed(0)]),
        vec![Effect::Show(full_hash('1')), Effect::StopShow]
    );
}

#[test]
fn a_key_pressed_during_the_effect_acts_at_once() {
    assert_eq!(
        effects_after(&twins_log(), &[enter(), elapsed(30), press_key(KeyCode::Char('y')), elapsed(10)]),
        vec![Effect::Show(full_hash('1')), Effect::Copy(full_hash('1'))]
    );
    assert_eq!(
        effects_after(
            &twins_log(),
            &[
                enter(),
                elapsed(120),
                enter(),
                elapsed(30),
                press_key(KeyCode::Char('j')),
                press_key(KeyCode::Char('y'))
            ]
        ),
        vec![Effect::Show(full_hash('1')), Effect::StopShow, Effect::Copy(full_hash('2'))]
    );
}

#[test]
fn closing_in_mid_course_slides_back_from_where_the_panel_was() {
    let opening = draw_inputs(&five_commits(), 100, 5, &[enter(), elapsed(30)]);
    let reversed = draw_inputs(&five_commits(), 100, 5, &[enter(), elapsed(30), enter(), elapsed(0)]);

    assert_eq!(mantle_columns(&opening, 0), mantle_columns(&reversed, 0));
}

fn numbered(count: usize) -> Vec<String> {
    (1..=count).map(|number| format!("line {number}")).collect()
}

fn scrolled_panel(count: usize, keys: &str) -> Buffer {
    let lines = numbered(count);
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();

    draw_inputs(&header_log(), 100, 16, &[opened("j"), vec![show(&lines)], typed(keys)].concat())
}

#[test]
fn j_with_the_panel_open_scrolls_the_diff_one_line_and_keeps_the_header() {
    let buffer = scrolled_panel(20, "jj");

    assert_eq!(text_from(&buffer, 1, 42), "second subject");
    assert_eq!(text_from(&buffer, 4, 42), "line 3");
    assert_eq!(text_from(&buffer, 14, 42), "line 13");
}

#[test]
fn j_with_the_panel_open_leaves_the_selected_commit_where_it_was() {
    let buffer = scrolled_panel(20, "j");

    assert_eq!(text_from(&buffer, 1, 42), "second subject");
    assert_eq!(buffer[(0, 1)].bg, SURFACE0);
}

#[test]
fn k_with_the_panel_open_scrolls_the_diff_back_one_line() {
    let buffer = scrolled_panel(20, "jjjk");

    assert_eq!(text_from(&buffer, 4, 42), "line 3");
}

#[test]
fn k_at_the_top_of_the_diff_stays_there() {
    let buffer = scrolled_panel(20, "kk");

    assert_eq!(text_from(&buffer, 4, 42), "line 1");
}

#[test]
fn j_stops_when_the_last_line_of_the_diff_is_at_the_bottom_of_the_panel() {
    let buffer = scrolled_panel(20, &"j".repeat(30));

    assert_eq!(text_from(&buffer, 4, 42), "line 10");
    assert_eq!(text_from(&buffer, 14, 42), "line 20");
}

#[test]
fn j_does_not_scroll_a_diff_that_fits_in_the_panel() {
    let buffer = scrolled_panel(11, "jjj");

    assert_eq!(text_from(&buffer, 4, 42), "line 1");
}

#[test]
fn a_scroll_stopped_at_the_bottom_needs_one_k_to_move_back_up() {
    let buffer = scrolled_panel(20, &format!("{}k", "j".repeat(30)));

    assert_eq!(text_from(&buffer, 4, 42), "line 9");
}

fn ctrl(key: char, times: usize) -> Vec<Input> {
    vec![Input::Key(KeyEvent::new(KeyCode::Char(key), CTRL)); times]
}

fn half_paged_panel(count: usize, chords: &[Input]) -> Buffer {
    let lines = numbered(count);
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();

    draw_inputs(&header_log(), 100, 16, &[opened("j"), vec![show(&lines)], chords.to_vec()].concat())
}

#[test]
fn ctrl_d_with_the_panel_open_scrolls_the_diff_half_the_panel_height_and_leaves_the_selection() {
    let buffer = half_paged_panel(30, &ctrl('d', 1));

    assert_eq!(text_from(&buffer, 1, 42), "second subject");
    assert_eq!(text_from(&buffer, 4, 42), "line 8");
    assert_eq!(buffer[(0, 1)].bg, SURFACE0);
}

#[test]
fn ctrl_u_with_the_panel_open_scrolls_the_diff_back_half_the_panel_height() {
    let buffer = half_paged_panel(30, &[ctrl('d', 2), ctrl('u', 1)].concat());

    assert_eq!(text_from(&buffer, 4, 42), "line 8");
}

#[test]
fn ctrl_u_at_the_top_of_the_diff_stays_there() {
    let buffer = half_paged_panel(30, &ctrl('u', 2));

    assert_eq!(text_from(&buffer, 4, 42), "line 1");
}

#[test]
fn ctrl_d_stops_when_the_last_line_of_the_diff_is_at_the_bottom_of_the_panel() {
    let buffer = half_paged_panel(20, &ctrl('d', 5));

    assert_eq!(text_from(&buffer, 4, 42), "line 10");
    assert_eq!(text_from(&buffer, 14, 42), "line 20");
}

#[test]
fn ctrl_d_does_not_scroll_a_diff_that_fits_in_the_panel() {
    let buffer = half_paged_panel(11, &ctrl('d', 2));

    assert_eq!(text_from(&buffer, 4, 42), "line 1");
}

#[test]
fn capital_g_with_the_panel_open_goes_to_the_end_of_the_diff_and_leaves_the_selection() {
    let buffer = scrolled_panel(30, "G");

    assert_eq!(text_from(&buffer, 4, 42), "line 20");
    assert_eq!(text_from(&buffer, 14, 42), "line 30");
    assert_eq!(text_from(&buffer, 1, 42), "second subject");
    assert_eq!(buffer[(0, 1)].bg, SURFACE0);
}

#[test]
fn g_with_the_panel_open_goes_back_to_the_start_of_the_diff() {
    let buffer = scrolled_panel(30, "Gg");

    assert_eq!(text_from(&buffer, 4, 42), "line 1");
    assert_eq!(buffer[(0, 1)].bg, SURFACE0);
}

#[test]
fn capital_g_does_not_scroll_a_diff_that_fits_in_the_panel() {
    let buffer = scrolled_panel(11, "G");

    assert_eq!(text_from(&buffer, 4, 42), "line 1");
}

fn alphabet(width: usize) -> String {
    (0..width).map(|column| char::from(b'a' + u8::try_from(column % 26).unwrap())).collect()
}

fn added_line(width: usize) -> Vec<Input> {
    let code = format!("+{}", alphabet(width));

    vec![show(&["\0", "diff --git a/f b/f", "@@ -0,0 +1 @@", &code])]
}

fn wide_panel(width: usize, keys: &str) -> Buffer {
    draw_inputs(&header_log(), 100, 16, &[opened("j"), added_line(width), typed(keys)].concat())
}

#[test]
fn l_with_the_panel_open_scrolls_the_diff_four_columns_and_keeps_the_header() {
    let buffer = wide_panel(70, "l");

    assert_eq!(text_from(&buffer, 7, 42), format!("  1 +{}", &alphabet(70)[4..55]));
    assert_eq!(text_from(&buffer, 1, 42), "second subject");
    assert_eq!(buffer[(0, 1)].bg, SURFACE0);
}

#[test]
fn l_stops_when_the_widest_line_ends_at_the_right_edge_of_the_panel() {
    let buffer = wide_panel(70, "llllll");

    assert_eq!(text_from(&buffer, 7, 42), format!("  1 +{}", &alphabet(70)[19..70]));
}

#[test]
fn h_scrolls_back_and_stops_at_the_first_column() {
    let buffer = wide_panel(70, "llhhhh");

    assert_eq!(text_from(&buffer, 7, 42), format!("  1 +{}", &alphabet(70)[..51]));
}

#[test]
fn l_does_not_scroll_a_diff_narrower_than_the_panel() {
    let buffer = wide_panel(50, "l");

    assert_eq!(text_from(&buffer, 7, 42), format!("  1 +{}", alphabet(50)));
}

#[test]
fn only_the_lines_of_code_count_in_the_width_l_stops_at() {
    let words = alphabet(200);
    let hunk = format!("@@ -0,0 +1 @@ {words}");
    let remark = format!("\\ {words}");
    let code = format!("+{}", alphabet(60));
    let lines = [&words, "\0", "diff --git a/f b/f", &hunk, &code, &remark];
    let inputs = [opened("j"), vec![show(&lines), show_failed(&words)], typed("llllll")].concat();

    let buffer = draw_inputs(&header_log(), 100, 16, &inputs);

    assert_eq!(text_from(&buffer, 8, 42), format!("  1 +{}", &alphabet(60)[9..]));
}

#[test]
fn without_frame_the_diff_scrolls_to_the_last_row_inside_the_blank_one_and_to_the_full_width() {
    let mut lines = vec!["\0".to_string(), "diff --git a/f b/f".to_string(), "@@ -0,0 +1,21 @@".to_string()];
    lines.extend(numbered(20).iter().map(|line| format!("+{line}")));
    lines.push(format!("+{}", alphabet(120)));
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let inputs = [opened("j"), vec![show(&lines)], typed(&format!("G{}", "l".repeat(10)))].concat();

    let buffer = draw_inputs(&header_log(), 99, 16, &inputs);

    assert_eq!(text_from(&buffer, 14, 0), format!(" 21 +{}", &alphabet(120)[26..120]));
    assert_eq!(text_from(&buffer, 15, 0), "");
}

fn shown_hash(name: &str) -> String {
    format!("{}{}", name.repeat(8), "0".repeat(32))
}

#[test]
fn capital_j_and_k_with_the_panel_open_stop_the_reader_and_start_the_one_of_the_new_commit() {
    assert_eq!(
        effects_after(&twins_log(), &[opened(""), typed("J")].concat()),
        vec![Effect::Show(full_hash('1')), Effect::StopShow, Effect::Show(full_hash('2'))]
    );
    assert_eq!(
        effects_after(&twins_log(), &[opened("j"), typed("K")].concat()),
        vec![Effect::Show(full_hash('2')), Effect::StopShow, Effect::Show(full_hash('1'))]
    );
}

#[test]
fn a_held_capital_j_stops_and_starts_a_reader_for_each_press() {
    assert_eq!(
        effects_after(&five_commits(), &[opened(""), typed("JJ")].concat()),
        vec![
            Effect::Show(shown_hash("e")),
            Effect::StopShow,
            Effect::Show(shown_hash("d")),
            Effect::StopShow,
            Effect::Show(shown_hash("c")),
        ]
    );
}

#[test]
fn capital_j_and_k_with_the_panel_closed_do_nothing() {
    let buffer = draw_inputs(&five_commits(), 100, 5, &typed("jJKK"));

    assert_eq!(buffer, draw_after(&five_commits(), 100, 5, "j"));
    assert_eq!(effects_after(&twins_log(), &typed("JK")), Vec::new());
}

#[test]
fn capital_j_is_a_character_of_the_query_during_the_input() {
    let inputs = [opened(""), typed("/J")].concat();

    assert_eq!(effects_after(&twins_log(), &inputs), vec![Effect::Show(full_hash('1'))]);
    assert!(last_row(&draw_inputs(&twins_log(), 100, 5, &inputs)).starts_with("/J "));
}

#[test]
fn capital_j_at_the_last_commit_and_capital_k_at_the_first_keep_the_reader() {
    assert_eq!(
        effects_after(&twins_log(), &[opened("j"), typed("J")].concat()),
        vec![Effect::Show(full_hash('2'))]
    );
    assert_eq!(
        effects_after(&twins_log(), &[opened(""), typed("K")].concat()),
        vec![Effect::Show(full_hash('1'))]
    );
}

#[test]
fn capital_j_shows_the_new_header_at_once_without_the_old_diff_and_scrolled_back_to_the_top_left() {
    let numbered_lines = numbered(30);
    let mut lines: Vec<&str> = numbered_lines.iter().map(String::as_str).collect();
    let wide = alphabet(120);
    lines.push(&wide);
    let inputs = [opened("j"), vec![show(&lines)], typed("jjjlll"), typed("K")].concat();

    let buffer = draw_inputs(&header_log(), 100, 16, &inputs);

    assert_eq!(text_from(&buffer, 1, 42), "first subject");
    assert!((4..15).all(|y| text_from(&buffer, y, 42).is_empty()));

    let refilled = draw_inputs(&header_log(), 100, 16, &[inputs, vec![show(&["new 1", "new 2"])]].concat());

    assert_eq!(text_from(&refilled, 4, 42), "new 1");
    assert_eq!(text_from(&refilled, 5, 42), "new 2");
}

#[test]
fn capital_j_with_the_panel_open_moves_the_selection_and_the_list_window_as_j_does_closed() {
    let panel = draw_inputs(&five_commits(), 100, 3, &[opened(""), typed("JJJ")].concat());
    let closed = draw_after(&five_commits(), 100, 3, "jjj");

    assert_eq!(highlighted_rows(&panel), highlighted_rows(&closed));
    assert_eq!(row_text(&panel, 0)[..40], row_text(&closed, 0)[..40]);
}

#[test]
fn n_with_the_panel_open_keeps_its_role_and_the_panel_follows_the_match() {
    let inputs = [bob_search(), opened(""), typed("n")].concat();

    assert_eq!(
        effects_after(&bob_on_rows_one_and_three(), &inputs),
        vec![Effect::Show(shown_hash("d")), Effect::StopShow, Effect::Show(shown_hash("b"))]
    );
}

#[test]
fn capital_n_with_the_panel_open_follows_the_previous_match() {
    let inputs = [bob_search(), opened(""), typed("nN")].concat();

    assert_eq!(
        effects_after(&bob_on_rows_one_and_three(), &inputs),
        vec![
            Effect::Show(shown_hash("d")),
            Effect::StopShow,
            Effect::Show(shown_hash("b")),
            Effect::StopShow,
            Effect::Show(shown_hash("d")),
        ]
    );
}

#[test]
fn submitting_a_search_with_the_panel_open_moves_the_panel_to_the_first_match() {
    let inputs = [opened(""), searching("Bob")].concat();

    assert_eq!(
        effects_after(&bob_on_rows_one_and_three(), &inputs),
        vec![Effect::Show(shown_hash("e")), Effect::StopShow, Effect::Show(shown_hash("d"))]
    );
}

#[test]
fn keeps_the_lane_of_a_commit_whose_parent_is_not_in_the_log_open_to_the_last_row() {
    let log = [
        line("bbbbbbb", "aaaaaaa", "", "1913600", "Ann", "b"),
        line("ccccccc", "ddddddd", "", "1913600", "Ann", "c"),
    ]
    .join("\n");

    let buffer = draw(&log, 40, 4);

    assert_eq!(graph(&buffer, 1, 3), "│ ●");
}

#[test]
fn after_g_and_a_taller_terminal_the_panel_shows_a_full_page_and_j_keeps_the_diff_where_it_is() {
    let lines = numbered(100);
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let before = [opened("j"), vec![show(&lines)], typed("G"), vec![Input::Resize(100, 42)]].concat();

    let grown = draw_inputs(&header_log(), 100, 16, &before);
    let moved = draw_inputs(&header_log(), 100, 16, &[before, typed("j")].concat());

    assert_eq!(text_from(&grown, 4, 42), "line 64");
    assert_eq!(text_from(&grown, 40, 42), "line 100");
    assert_eq!(text_from(&moved, 4, 42), "line 64");
    assert_eq!(text_from(&moved, 40, 42), "line 100");
}

#[test]
fn after_a_wider_terminal_l_keeps_the_diff_where_it_is() {
    let before = [opened("j"), added_line(100), typed("llllll"), vec![Input::Resize(150, 16)]].concat();

    let grown = draw_inputs(&header_log(), 100, 16, &before);
    let moved = draw_inputs(&header_log(), 100, 16, &[before, typed("l")].concat());

    let expected = format!("  1 +{}", &alphabet(100)[19..100]);
    assert_eq!(text_from(&grown, 7, 62), expected);
    assert_eq!(text_from(&moved, 7, 62), expected);
}

#[test]
fn the_diff_rows_are_the_terminal_height_less_the_status_line_the_two_panel_edges_and_the_header() {
    assert_eq!(panel_diff_rows(20, 1), 14);
    assert_eq!(panel_diff_rows(20, 2), 13);
    assert_eq!(panel_diff_rows(3, 1), 0);
}

fn colour_of(buffer: &Buffer, y: u16, text: &str) -> Color {
    cell_at(buffer, y, text).fg
}

#[test]
fn the_file_list_shows_the_added_lines_of_each_file_in_green_and_the_removed_ones_in_red_without_zero_counters() {
    let buffer = panel_with(&["\0", "", "22\t15\tsrc/draw.rs", "8\t0\ta.rs", "0\t6\tb.rs", "0\t0\tc.rs"]);

    assert_eq!(text_from(&buffer, 5, 42), "  src/draw.rs  +22 -15");
    assert_eq!(text_from(&buffer, 6, 42), "  a.rs         +8");
    assert_eq!(text_from(&buffer, 7, 42), "  b.rs         -6");
    assert_eq!(text_from(&buffer, 8, 42), "  c.rs");
    assert_eq!(colour_of(&buffer, 5, "+"), GREEN);
    assert_eq!(colour_of(&buffer, 5, "-"), RED);
}

#[test]
fn the_file_list_opens_with_the_number_of_files_and_the_totals() {
    let two = panel_with(&["\0", "", "22\t15\ta.rs", "35\t30\tb.rs"]);
    let one = panel_with(&["\0", "", "0\t4\ta.rs"]);

    assert_eq!(text_from(&two, 4, 42), "2 files  +57 -45");
    assert_eq!(text_from(&one, 4, 42), "1 file  -4");
    assert_eq!(colour_of(&two, 4, "+"), GREEN);
    assert_eq!(colour_of(&two, 4, "-"), RED);
}

#[test]
fn the_file_list_says_binary_for_a_binary_file_and_shows_both_names_of_a_rename() {
    let buffer = panel_with(&[
        "\0",
        "",
        "-\t-\tbin",
        "1\t2\ta.txt => d/c.txt",
        "0\t0\ts/{ => d}/e",
        "3\t0\ts/{f.rs => g.rs}",
    ]);

    assert_eq!(text_from(&buffer, 4, 42), "4 files  +4 -2");
    assert_eq!(text_from(&buffer, 5, 42), "  bin              binary");
    assert_eq!(text_from(&buffer, 6, 42), "  a.txt → d/c.txt  +1 -2");
    assert_eq!(text_from(&buffer, 7, 42), "  s/e → s/d/e");
    assert_eq!(text_from(&buffer, 8, 42), "  s/f.rs → s/g.rs  +3");
}

#[test]
fn a_path_too_long_for_the_list_is_cut_at_its_start_and_the_counters_stay_in_their_column() {
    let long = format!("{}/draw/tests.rs", "deep".repeat(20));
    let lines = ["\0", "", &format!("22\t15\t{long}"), "1\t0\ta.rs"];

    let buffer = panel_with(&lines);

    assert_eq!(text_from(&buffer, 5, 42), format!("  …{}  +22 -15", &long[long.len() - 44..]));
    assert!(text_from(&buffer, 5, 42).contains("/draw/tests.rs"));
    assert_eq!(column_of(&buffer, 5, "+22"), column_of(&buffer, 6, "+1"));
}

#[test]
fn a_bidirectional_character_in_a_listed_path_is_drawn_as_its_code_point() {
    let buffer = panel_with(&["\0", "", "1\t0\ta\u{202e}b"]);

    assert_eq!(text_from(&buffer, 5, 42), "  a<U+202E>b  +1");
}

#[test]
fn a_commit_without_a_file_has_no_file_list() {
    let buffer = panel_with(&["only a message", "\0"]);

    assert_eq!(text_from(&buffer, 4, 42), "only a message");
    assert!((5..15).all(|y| text_from(&buffer, y, 42).is_empty()));
}

/// The panel after `inputs`, over two files of twelve lines each, `a1` to `a12` then `b1` to `b12`, in a terminal `height` rows high.
fn two_files_after(height: u16, inputs: Vec<Input>) -> Buffer {
    let lines: Vec<String> = ["\0", "", "12\t0\ta", "12\t0\tb", "", "diff --git a/a b/a"]
        .into_iter()
        .map(str::to_string)
        .chain((1..=12).map(|number| format!("a{number}")))
        .chain(["diff --git a/b b/b".to_string()])
        .chain((1..=12).map(|number| format!("b{number}")))
        .collect();
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();

    draw_inputs(&header_log(), 100, height, &[opened("j"), vec![show(&lines)], inputs].concat())
}

/// The rows `first` to `last` of the panel in a terminal 100 columns wide.
fn panel_texts(buffer: &Buffer, first: u16, last: u16) -> Vec<String> {
    (first..=last).map(|y| text_from(buffer, y, 42)).collect()
}

#[test]
fn the_banner_of_the_file_being_read_stays_under_the_header_as_j_and_k_scroll() {
    let down = two_files_after(16, typed("jjjjjj"));
    let back = two_files_after(16, typed("jjjjjjk"));

    assert_eq!(panel_texts(&down, 4, 5), [banner("a", "+12"), "    a3".to_string()]);
    assert_eq!(down[(42, 4)].bg, SURFACE0);
    assert_eq!(panel_texts(&back, 4, 5), [banner("a", "+12"), "    a2".to_string()]);
}

#[test]
fn the_stuck_banner_gives_way_to_the_next_files_banner() {
    let last_line = two_files_after(16, typed(&"j".repeat(16)));
    let gap = two_files_after(16, typed(&"j".repeat(17)));
    let past = two_files_after(16, typed(&"j".repeat(19)));

    assert_eq!(panel_texts(&last_line, 4, 6), [banner("a", "+12"), String::new(), banner("b", "+12")]);
    assert_eq!(panel_texts(&gap, 4, 6), [String::new(), banner("b", "+12"), "    b1".to_string()]);
    assert_eq!(panel_texts(&past, 4, 5), [banner("b", "+12"), "    b2".to_string()]);
}

#[test]
fn no_banner_is_stuck_while_the_message_or_the_file_list_is_at_the_top() {
    let list = two_files_after(16, typed("j"));
    let message = two_files_after(16, typed(""));

    assert_eq!(panel_texts(&message, 4, 4), ["2 files  +24"]);
    assert_eq!(panel_texts(&list, 4, 4), ["  a  +12"]);
}

#[test]
fn ctrl_d_ctrl_u_g_and_capital_g_keep_the_banner_of_the_file_being_read() {
    let half_down = two_files_after(16, ctrl('d', 1));
    let half_back = two_files_after(16, [ctrl('d', 2), ctrl('u', 1)].concat());
    let bottom = two_files_after(16, typed("G"));
    let top = two_files_after(16, typed("Gg"));

    assert_eq!(panel_texts(&half_down, 4, 5), [banner("a", "+12"), "    a4".to_string()]);
    assert_eq!(panel_texts(&half_back, 4, 5), [banner("a", "+12"), "    a4".to_string()]);
    assert_eq!(panel_texts(&bottom, 4, 5), [banner("b", "+12"), "    b3".to_string()]);
    assert_eq!(text_from(&bottom, 14, 42), "    b12");
    assert_eq!(text_from(&top, 4, 42), "2 files  +24");
}

#[test]
fn a_diff_of_one_row_shows_its_line_rather_than_the_stuck_banner() {
    let bottom = two_files_after(6, typed("G"));

    assert_eq!(text_from(&bottom, 4, 42), "    b12");
}

#[test]
fn ctrl_d_and_ctrl_u_skip_no_line_under_the_stuck_banner_of_a_short_terminal() {
    let under_banner = |chords: Vec<Input>| text_from(&two_files_after(7, chords), 5, 42);

    assert_eq!([4, 5, 6].map(|times| under_banner(ctrl('d', times))), ["    a1", "    a2", "    a3"]);
    assert_eq!(under_banner([ctrl('d', 6), ctrl('u', 1)].concat()), "    a2");
}

/// A banner of the 56 columns inside the frame of a panel in a terminal 100 columns wide.
fn banner(left: &str, right: &str) -> String {
    let filler = 56 - 2 - left.width() - right.width();

    format!(" {left}{}{right}", " ".repeat(filler)).trim_end().to_string()
}

#[test]
fn each_file_of_the_diff_opens_on_a_blank_line_then_a_full_width_banner_in_place_of_gits_lines() {
    let buffer = panel_with(&[
        "\0",
        "",
        "22\t15\ta.rs",
        "0\t6\tb.rs",
        "",
        "---",
        "diff --git a/a.rs b/a.rs",
        "index 1..2 100644",
        "--- a/a.rs",
        "+++ b/a.rs",
        "@@ -1 +1 @@",
        "--- kept",
        "+++ kept",
        "diff --git a/b.rs b/b.rs",
    ]);

    assert_eq!(text_from(&buffer, 6, 42), "  b.rs  -6");
    assert_eq!(text_from(&buffer, 7, 42), "");
    assert_eq!(text_from(&buffer, 8, 42), banner("a.rs", "+22 -15"));
    assert_eq!(text_from(&buffer, 9, 42), "  ⋯");
    assert_eq!(text_from(&buffer, 10, 42), "  1 --- kept");
    assert_eq!(text_from(&buffer, 11, 42), "  1 +++ kept");
    assert_eq!(text_from(&buffer, 12, 42), "");
    assert_eq!(text_from(&buffer, 13, 42), banner("b.rs", "-6"));
    assert!((42..98).all(|x| buffer[(x, 8)].bg == SURFACE0));
    assert_eq!(buffer[(98, 8)].bg, MANTLE);
    assert_eq!(cell_at(&buffer, 8, "a.rs").fg, TEXT);
    assert!(cell_at(&buffer, 8, "a.rs").modifier.contains(Modifier::BOLD));
    assert_eq!(colour_of(&buffer, 8, "+"), GREEN);
    assert_eq!(colour_of(&buffer, 8, "-"), RED);
}

#[test]
fn a_banner_says_new_or_deleted_in_grey_binary_and_the_change_of_mode() {
    let buffer = panel_with(&[
        "\0",
        "diff --git a/n b/n",
        "new file mode 100644",
        "index 0..1",
        "diff --git a/d b/d",
        "deleted file mode 100644",
        "Binary files a/d and /dev/null differ",
        "diff --git a/m b/m",
        "old mode 100644",
        "new mode 100755",
        "diff --cc c",
        "mode 100644,100644..100755",
    ]);

    assert_eq!(text_from(&buffer, 5, 42), " n new");
    assert_eq!(text_from(&buffer, 7, 42), " d deleted");
    assert_eq!(text_from(&buffer, 9, 42), " m mode 100644 → 100755");
    assert_eq!(text_from(&buffer, 11, 42), " c mode 100644 → 100755");
    assert_eq!(colour_of(&buffer, 5, "new"), OVERLAY_COLOR);
    assert_eq!(colour_of(&buffer, 7, "deleted"), OVERLAY_COLOR);
}

#[test]
fn a_banner_says_binary_for_counters_and_shows_both_names_of_a_rename() {
    let buffer = panel_with(&[
        "\0",
        "",
        "-\t-\tbin",
        "1\t2\ta.txt => d/c.txt",
        "",
        "diff --git a/bin b/bin",
        "Binary files a/bin and b/bin differ",
        "diff --git a/a.txt b/d/c.txt",
        "similarity index 90%",
        "rename from a.txt",
        "rename to d/c.txt",
    ]);

    assert_eq!(text_from(&buffer, 8, 42), banner("bin", "binary"));
    assert_eq!(text_from(&buffer, 10, 42), banner("a.txt → d/c.txt", "+1 -2"));
}

#[test]
fn a_banner_takes_the_counters_of_its_own_path_even_when_the_list_has_more_files() {
    let buffer = panel_with(&["\0", "", "1\t0\ta", "2\t0\tb", "3\t0\tc", "", "diff --cc c"]);

    assert_eq!(text_from(&buffer, 9, 42), banner("c", "+3"));
}

#[test]
fn a_name_holding_an_arrow_keeps_its_counters_and_is_not_read_as_a_rename() {
    let buffer = panel_with(&["\0", "", "1\t0\tx => y", "", "diff --git a/x => y b/x => y"]);

    assert_eq!(text_from(&buffer, 5, 42), "  x => y  +1");
    assert_eq!(text_from(&buffer, 7, 42), banner("x => y", "+1"));
}

#[test]
fn a_path_too_long_for_a_banner_is_cut_at_its_start() {
    let long = format!("{}/draw/tests.rs", "deep".repeat(20));
    let header = format!("diff --git a/{long} b/{long}");
    let counter = format!("22\t15\t{long}");

    let buffer = panel_with(&["\0", "", &counter, "", &header]);

    let expected = format!(" …{}  +22 -15", &long[long.len() - 44..]);
    assert_eq!(text_from(&buffer, 7, 42), expected);
}

#[test]
fn h_and_l_leave_the_banners_in_place_and_gits_hidden_lines_do_not_widen_the_scroll() {
    let header = format!("diff --git a/{0} b/{0}", "n".repeat(80));
    let index = format!("index {}", "0".repeat(80));
    let code = format!("+{}", alphabet(59));
    let lines = ["\0", &header, &index, "@@ -0,0 +1 @@", &code];

    let buffer = draw_inputs(&header_log(), 100, 16, &[opened("j"), vec![show(&lines)], typed("llllll")].concat());

    assert!(text_from(&buffer, 5, 42).starts_with(" …nnn"));
    assert_eq!(text_from(&buffer, 7, 42), format!("  1 +{}", &alphabet(59)[8..]));
}

#[test]
fn capital_g_reaches_the_last_line_of_a_diff_with_banners() {
    let mut lines = vec!["\0", "", "1\t0\ta", "", "diff --git a/a b/a", "index 1..2", "@@ -0,0 +1 @@"];
    lines.extend(["x"; 12]);
    lines.push("last");

    let buffer = draw_inputs(&header_log(), 100, 16, &[opened("j"), vec![show(&lines)], typed("G")].concat());

    assert_eq!(text_from(&buffer, 4, 42), banner("a", "+1"));
    assert_eq!(text_from(&buffer, 14, 42), "    last");
}

#[test]
fn h_and_l_leave_the_file_list_in_place_and_capital_g_reaches_the_diff_under_it() {
    let mut lines = vec!["\0", "", "1\t0\ta.rs", "", "diff --git a/a.rs b/a.rs", "@@ -1 +1 @@"];
    let wide = format!(" {}", alphabet(70));
    lines.extend([" x"; 11]);
    lines.push(&wide);

    let buffer = draw_inputs(&header_log(), 100, 16, &[opened("j"), vec![show(&lines)], typed("l")].concat());
    let bottom = draw_inputs(&header_log(), 100, 16, &[opened("j"), vec![show(&lines)], typed("G")].concat());

    assert_eq!(text_from(&buffer, 5, 42), "  a.rs  +1");
    assert_eq!(text_from(&bottom, 14, 42), format!(" 12  {}", alphabet(51)));
}
