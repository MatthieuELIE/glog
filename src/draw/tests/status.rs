use ratatui::{
    backend::Backend,
    buffer::Buffer,
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    style::{Color, Modifier},
};

use crate::{
    history::Identity,
    nav::{Effect, Loading},
    status::StatusContext,
};

use super::{
    BASE, Input, OVERLAY_COLOR, RED, SUBTEXT, TEXT, arrived_bob, bob_on_rows_one_and_three, bob_search, commit, ctrl, draw, draw_after,
    draw_identified, draw_inputs, draw_inputs_identified, draw_loading, draw_loading_chords, effects_after, five_commits, full_hash,
    highlighted_rows, last_row, line, opened, press_key, replay, row_text, searched, searching, three_commits, twins_log, typed,
};

fn cursor_after(log: &str, width: u16, height: u16, inputs: &[Input]) -> Option<(u16, u16)> {
    let (mut terminal, _) = replay(log, width, height, inputs, &Loading::Done, &StatusContext::default());

    terminal.backend_mut().get_cursor_position().ok().map(|position| (position.x, position.y))
}

#[test]
fn ends_a_cut_status_text_that_starts_with_a_variation_selector_emoji_on_an_ellipsis_within_its_room() {
    let failed = Loading::Failed("♻️ fatal: bad object in the repository history".to_string());

    let buffer = draw_loading(&three_commits(), 21, 4, "", &failed);

    assert_eq!(last_row(&buffer), "♻️  fatal: bad …  1/3 ");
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

fn status_after(log: &str, width: u16, inputs: &[Input], identity: &StatusContext) -> String {
    last_row(&draw_inputs_identified(log, width, 5, inputs, &Loading::Done, identity))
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
fn capital_j_is_a_character_of_the_query_during_the_input() {
    let inputs = [opened(""), typed("/J")].concat();

    assert_eq!(effects_after(&twins_log(), &inputs), vec![Effect::Show(full_hash('1'))]);
    assert!(last_row(&draw_inputs(&twins_log(), 100, 5, &inputs)).starts_with("/J "));
}
