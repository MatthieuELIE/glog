use super::{Kind, Line, Panel, fit_panel, receive, scroll, scroll_sideways};
use crate::panel::Shown;

fn kinds_of(lines: &[&str]) -> Vec<Kind> {
    let shown = Shown::Lines(lines.iter().map(|line| line.to_string()).collect());

    receive(Panel::new(0), shown).lines.iter().map(|line| line.kind).collect()
}

#[test]
fn a_message_line_starting_like_a_diff_line_keeps_the_context_colour() {
    let kinds = kinds_of(&["    @@ quoted", "- a bullet", "diff wrapped prose", "diff -u not a header"]);

    assert_eq!(kinds, vec![Kind::Context; 4]);
}

#[test]
fn a_simple_diff_after_the_message_keeps_its_colours() {
    let kinds = kinds_of(&["@@ quoted", "diff --git a/f b/f", "@@ -1 +1 @@", "-old", "+new", " same"]);

    assert_eq!(kinds, vec![Kind::Context, Kind::File, Kind::Hunk, Kind::Remove, Kind::Add, Kind::Context]);
}

#[test]
fn a_combined_diff_keeps_its_colours() {
    let kinds = kinds_of(&["diff --cc f", "@@@ -1 -1 +1 @@@", "- old", " +new", "++both", "  same"]);

    assert_eq!(kinds, vec![Kind::File, Kind::Hunk, Kind::Remove, Kind::Add, Kind::Add, Kind::Context]);
}

#[test]
fn a_combined_diff_marked_combined_keeps_its_colours() {
    let kinds = kinds_of(&["diff --combined f", "@@@ -1 -1 +1 @@@", "--x"]);

    assert_eq!(kinds, vec![Kind::File, Kind::Hunk, Kind::Remove]);
}

fn panel_of(count: usize, width: usize) -> Panel {
    let lines = (0..count)
        .map(|_| Line {
            kind: Kind::Context,
            text: "x".repeat(width),
        })
        .collect();

    Panel { lines, ..Panel::new(0) }
}

#[test]
fn fit_panel_pulls_the_scroll_back_when_the_panel_grew_taller() {
    let bottom = scroll(panel_of(30, 10), true, 100, 10);
    assert_eq!(bottom.scroll, 20);

    assert_eq!(fit_panel(bottom, 25, 10).scroll, 5);
}

#[test]
fn fit_panel_pulls_the_sideways_offset_back_when_the_panel_grew_wider() {
    let right = scroll_sideways(panel_of(3, 50), true, 100, 20);
    assert_eq!(right.sideways, 30);

    assert_eq!(fit_panel(right, 10, 45).sideways, 5);
}

#[test]
fn fit_panel_leaves_the_scroll_and_the_offset_inside_the_bounds_alone() {
    let panel = Panel {
        scroll: 3,
        sideways: 4,
        ..panel_of(30, 50)
    };

    assert_eq!(fit_panel(panel.clone(), 10, 20), panel);
}

#[test]
fn fit_panel_shows_the_whole_diff_from_its_first_line_when_it_fits() {
    let panel = Panel {
        scroll: 7,
        sideways: 7,
        ..panel_of(5, 10)
    };

    let fitted = fit_panel(panel, 10, 20);

    assert_eq!((fitted.scroll, fitted.sideways), (0, 0));
}
