use std::time::Duration;

use ratatui::{
    buffer::Buffer,
    crossterm::event::KeyCode,
    style::{Color, Modifier},
};
use unicode_width::UnicodeWidthStr;

use crate::{
    geometry::panel_diff_rows,
    nav::{Effect, Loading},
    panel::Shown,
    status::StatusContext,
};

use super::{
    BLUE, GREEN, Input, OVERLAY_COLOR, RED, SUBTEXT, SURFACE0, SURFACE1, TEXT, bob_on_rows_one_and_three, bob_search, cell_at, column_of, ctrl,
    draw_after, draw_inputs, draw_inputs_identified, effects_after, five_commits, full_hash, highlighted_rows, last_row, line, opened, press_key,
    row_text, searching, twins_log, typed,
};

fn header_log() -> String {
    [
        line(&full_hash('1'), "", "", "1740800", "Bartholomew", "first subject"),
        line(&full_hash('2'), "", "", "790400", "Ann", "second subject"),
    ]
    .join("\n")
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

const NOTICE: &str = "diff truncated at 10,000 lines";

fn truncated_panel_with(lines: &[&str]) -> Buffer {
    let truncated = Input::Show(Shown::Truncated(NOTICE.to_string()));

    draw_inputs(&header_log(), 100, 16, &[opened("j"), vec![show(lines), truncated, show_done()]].concat())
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
    let buffer = truncated_panel_with(&["\0", "diff --git a/f b/f", "@@ -1 +1 @@", "+new", "\\ No newline at end of file"]);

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
    let buffer = truncated_panel_with(&[
        "\0",
        "diff --git a/f b/f",
        "@@ -1 +1,2 @@",
        "-old",
        "\\ No newline at end of file",
        "+new",
        "",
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
fn a_file_list_cut_by_the_truncation_opens_with_a_partial_count_and_no_total() {
    let buffer = truncated_panel_with(&["\0", "", "22\t15\ta.rs", "35\t30\tb.rs"]);

    assert_eq!(
        rows_from(&buffer, 4, 7),
        ["2+ files", "  a.rs  +22 -15", "  b.rs  +35 -30", &format!("    {NOTICE}")]
    );
    assert_eq!(colour_of(&buffer, 4, "2+"), OVERLAY_COLOR);
}

#[test]
fn a_file_list_read_to_the_blank_line_after_it_keeps_its_total_when_the_diff_is_truncated() {
    let notice = format!("    {NOTICE}");
    let list = ["\0", "", "22\t15\ta.rs", "35\t30\tb.rs", ""];

    let after_the_list = truncated_panel_with(&list);
    let in_the_diff = truncated_panel_with(&[&list[..], &["diff --git a/a.rs b/a.rs"]].concat());

    assert_eq!(
        rows_from(&after_the_list, 4, 7),
        ["2 files  +57 -45", "  a.rs  +22 -15", "  b.rs  +35 -30", &notice]
    );
    assert_eq!(text_from(&in_the_diff, 4, 42), "2 files  +57 -45");
    assert_eq!(text_from(&in_the_diff, 9, 42), notice);
}

#[test]
fn a_line_of_the_message_or_of_a_file_that_reads_like_the_notice_leaves_the_total_of_the_file_list() {
    let buffer = panel_with(&[NOTICE, "\0", "", &format!("22\t15\t{NOTICE}")]);

    assert_eq!(rows_from(&buffer, 4, 7), [NOTICE, "", "1 file  +22 -15", &format!("  {NOTICE}  +22 -15")]);
}

#[test]
fn a_message_cut_by_the_truncation_has_no_file_list() {
    let buffer = truncated_panel_with(&["body", "1\t2\tfake"]);

    assert_eq!(rows_from(&buffer, 4, 7), ["body", "1   2   fake", &format!("    {NOTICE}"), ""]);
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
fn a_rename_to_a_name_holding_an_arrow_leaves_the_file_list_as_it_is() {
    let buffer = panel_with(&["\0", "", "1\t0\tz => x => y", "", "diff --git a/z b/x => y"]);

    assert_eq!(text_from(&buffer, 5, 42), "  z → x => y  +1");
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
