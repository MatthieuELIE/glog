use super::{Kind, Line, Panel, fit_panel, receive, scroll, scroll_sideways};
use crate::panel::Shown;

fn kinds_of(lines: &[&str]) -> Vec<Kind> {
    let shown = Shown::Lines(lines.iter().map(|line| line.to_string()).collect());

    receive(Panel::new(0), shown).lines.iter().map(|line| line.kind).collect()
}

#[test]
fn a_message_line_starting_like_a_diff_line_stays_message() {
    let kinds = kinds_of(&["    @@ quoted", "- a bullet", "diff wrapped prose", "diff --git a/f b/f"]);

    assert_eq!(kinds, vec![Kind::Message; 4]);
}

#[test]
fn a_simple_diff_after_the_message_keeps_its_colours() {
    let kinds = kinds_of(&["@@ quoted", "\0", "diff --git a/f b/f", "@@ -1 +1 @@", "-old", "+new", " same"]);

    assert_eq!(
        kinds,
        vec![Kind::Message, Kind::File(0), Kind::Hunk, Kind::Remove, Kind::Add, Kind::Context]
    );
}

#[test]
fn a_combined_diff_keeps_its_colours() {
    let kinds = kinds_of(&["\0", "diff --cc f", "@@@ -1 -1 +1 @@@", "- old", " +new", "++both", "  same"]);

    assert_eq!(kinds, vec![Kind::File(0), Kind::Hunk, Kind::Remove, Kind::Add, Kind::Add, Kind::Context]);
}

#[test]
fn a_combined_diff_marked_combined_keeps_its_colours() {
    let kinds = kinds_of(&["\0", "diff --combined f", "@@@ -1 -1 +1 @@@", "--x"]);

    assert_eq!(kinds, vec![Kind::File(0), Kind::Hunk, Kind::Remove]);
}

#[test]
fn a_merge_that_keeps_the_mode_of_its_first_parent_says_no_change_of_mode() {
    let shown = Shown::Lines(["\0", "diff --cc f", "mode 100755,100644..100755"].map(String::from).to_vec());

    let panel = receive(Panel::new(0), shown);

    assert_eq!(panel.banners[0].change, None);
}

fn panel_of(count: usize, width: usize) -> Panel {
    let lines = (0..count)
        .map(|_| Line {
            kind: Kind::Context,
            text: "x".repeat(width),
            number: None,
            signs: 1,
        })
        .collect();

    Panel { lines, ..Panel::new(0) }
}

#[test]
fn fit_panel_pulls_the_scroll_back_when_the_panel_grew_taller() {
    let bottom = scroll(panel_of(30, 10), true, 100, 10, 10);
    assert_eq!(bottom.scroll, 20);

    assert_eq!(fit_panel(bottom, 25, 10).scroll, 5);
}

#[test]
fn fit_panel_pulls_the_sideways_offset_back_when_the_panel_grew_wider() {
    let right = scroll_sideways(panel_of(3, 50), true, 100, 20);
    assert_eq!(right.sideways, 34);

    assert_eq!(fit_panel(right, 10, 45).sideways, 9);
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

fn renames_of(numstat_paths: &[&str]) -> Vec<(Option<String>, String)> {
    let mut lines = vec!["\0".to_string()];
    lines.extend(numstat_paths.iter().map(|path| format!("0\t0\t{path}")));

    receive(Panel::new(0), Shown::Lines(lines))
        .files
        .into_iter()
        .map(|file| (file.old_path, file.path))
        .collect()
}

fn renamed(old: &str, new: &str) -> (Option<String>, String) {
    (Some(old.to_string()), new.to_string())
}

#[test]
fn a_rename_inside_a_directory_named_with_braces_keeps_them() {
    let renames = renames_of(&["{{name}}/{a.py => b.py}", "{{a} => {b}}/f.py"]);

    assert_eq!(renames, vec![renamed("{{name}}/a.py", "{{name}}/b.py"), renamed("{a}/f.py", "{b}/f.py")]);
}

#[test]
fn a_rename_between_names_starting_and_ending_with_braces_keeps_them() {
    let renames = renames_of(&["x/{{a}.rs => {b}.rs}", "{a} => {b}"]);

    assert_eq!(renames, vec![renamed("x/{a}.rs", "x/{b}.rs"), renamed("{a}", "{b}")]);
}
