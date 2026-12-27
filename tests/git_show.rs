mod common;

use common::TempDir;
use glog::{
    panel::{Banner, Change, FileCount, Kind, Panel, Row, Shown, receive, rows},
    read::start_show,
};
use std::{
    fs,
    path::Path,
    sync::mpsc::{Receiver, TryRecvError},
    time::{Duration, Instant},
};

fn head_hash(dir: &TempDir) -> String {
    dir.git_output(&["rev-parse", "HEAD"]).trim().to_string()
}

fn shown(dir: &Path, hash: &str) -> Vec<Shown> {
    start_show(dir, hash).unwrap().events.iter().collect()
}

fn shown_lines(events: &[Shown]) -> Vec<String> {
    events
        .iter()
        .flat_map(|event| match event {
            Shown::Lines(lines) => lines.clone(),
            _ => Vec::new(),
        })
        .collect()
}

fn repository_with_file(content: &[u8]) -> TempDir {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    fs::write(dir.path().join("f.txt"), content).unwrap();
    dir.git(&["add", "f.txt"]);
    dir.git(&["commit", "-q", "-m", "subject", "-m", "body text"]);

    dir
}

#[test]
fn reads_the_body_then_the_files_with_their_counters_then_the_patch_of_a_real_commit() {
    let dir = repository_with_file(b"one\ntwo\n");

    let events = shown(dir.path(), &head_hash(&dir));

    let lines = shown_lines(&events);
    let position = |text: &str| lines.iter().position(|line| line.contains(text)).unwrap();
    assert!(position("body text") < position("\0"));
    assert!(position("\0") < position("2\t0\tf.txt"));
    assert!(position("2\t0\tf.txt") < position("diff --git a/f.txt b/f.txt"));
    assert!(position("diff --git a/f.txt b/f.txt") < position("+one"));
    assert!(matches!(events.last(), Some(Shown::Done)));
    assert!(!lines.iter().any(|line| line.contains("subject")));
}

fn panel_of_head(dir: &TempDir) -> Panel {
    shown(dir.path(), &head_hash(dir)).into_iter().fold(Panel::new(0), receive)
}

fn counted(path: &str, counts: Option<(usize, usize)>) -> FileCount {
    FileCount {
        path: path.to_string(),
        old_path: None,
        counts,
    }
}

fn message_of(panel: &Panel) -> Vec<&str> {
    panel
        .lines
        .iter()
        .take_while(|line| line.kind == Kind::Message)
        .map(|line| line.text.as_str())
        .collect()
}

#[test]
fn a_message_line_that_looks_like_a_file_counter_stays_message() {
    let dir = repository_with_file(b"one\n");
    dir.git(&["commit", "-q", "--allow-empty", "-m", "subject", "-m", "1\t2\tfake"]);

    let panel = panel_of_head(&dir);

    assert_eq!(message_of(&panel), vec!["1   2   fake"]);
    assert_eq!(panel.files, Vec::new());
}

#[test]
fn reads_an_accented_name_as_it_is() {
    let dir = repository_with_file(b"one\n");
    fs::write(dir.path().join("né w.txt"), b"one\ntwo\n").unwrap();
    dir.git(&["add", "."]);
    dir.git(&["commit", "-q", "-m", "accent"]);

    let panel = panel_of_head(&dir);

    assert_eq!(panel.files, vec![counted("né w.txt", Some((2, 0)))]);
}

#[test]
fn reads_a_binary_file_without_counters_and_a_rename_with_both_names() {
    let dir = repository_with_file(b"one\ntwo\nthree\n");
    fs::create_dir(dir.path().join("d")).unwrap();
    fs::write(dir.path().join("d/old.txt"), b"a\nb\nc\n").unwrap();
    dir.git(&["add", "."]);
    dir.git(&["commit", "-q", "-m", "before"]);
    dir.git(&["mv", "f.txt", "g.txt"]);
    fs::create_dir(dir.path().join("d/sub")).unwrap();
    dir.git(&["mv", "d/old.txt", "d/sub/old.txt"]);
    fs::write(dir.path().join("bin"), b"a\0b").unwrap();
    dir.git(&["add", "."]);
    dir.git(&["commit", "-q", "-m", "after"]);

    let panel = panel_of_head(&dir);

    let renamed = |old: &str, new: &str| FileCount {
        old_path: Some(old.to_string()),
        ..counted(new, Some((0, 0)))
    };
    assert_eq!(
        panel.files,
        vec![counted("bin", None), renamed("d/old.txt", "d/sub/old.txt"), renamed("f.txt", "g.txt")]
    );
}

#[test]
fn a_commit_without_a_file_has_no_file_and_no_banner() {
    let dir = repository_with_file(b"one\n");
    dir.git(&["commit", "-q", "--allow-empty", "-m", "nothing"]);

    let panel = panel_of_head(&dir);

    assert_eq!((panel.files, panel.banners, panel.lines), (Vec::new(), Vec::new(), Vec::new()));
}

fn banner_of(path: &str, change: Option<Change>) -> Banner {
    Banner {
        path: path.to_string(),
        old_path: None,
        change,
    }
}

fn line_texts(panel: &Panel) -> Vec<&str> {
    panel.lines.iter().map(|line| line.text.as_str()).collect()
}

#[test]
fn opens_a_banner_for_a_rename_a_binary_file_a_change_of_mode_and_an_accented_name() {
    let dir = repository_with_file(b"one\ntwo\nthree\n");
    fs::write(dir.path().join("run.sh"), b"exit\n").unwrap();
    dir.git(&["add", "."]);
    dir.git(&["commit", "-q", "-m", "before"]);
    dir.git(&["mv", "f.txt", "g h.txt"]);
    fs::write(dir.path().join("bin"), b"a\0b").unwrap();
    fs::write(dir.path().join("né w.txt"), b"one\n").unwrap();
    dir.git(&["add", "."]);
    dir.git(&["update-index", "--chmod=+x", "run.sh"]);
    dir.git(&["commit", "-q", "-m", "after"]);

    let panel = panel_of_head(&dir);

    let renamed = Banner {
        old_path: Some("f.txt".to_string()),
        ..banner_of("g h.txt", None)
    };
    let executable = Change::Mode {
        old: "100644".to_string(),
        new: "100755".to_string(),
    };
    assert_eq!(
        panel.banners,
        vec![
            banner_of("bin", Some(Change::New)),
            renamed,
            banner_of("né w.txt", Some(Change::New)),
            banner_of("run.sh", Some(executable)),
        ]
    );
    assert_eq!(line_texts(&panel), vec!["", "", "", "", "+one", ""]);
    assert_eq!(panel.lines[4].number, Some(1));
}

#[test]
fn reads_a_name_holding_an_arrow_as_one_name() {
    let dir = repository_with_file(b"one\n");
    fs::write(dir.path().join("x => y"), b"one\n").unwrap();
    dir.git(&["add", "."]);
    dir.git(&["commit", "-q", "-m", "arrow"]);

    let panel = panel_of_head(&dir);

    assert_eq!(panel.files, vec![counted("x => y", Some((1, 0)))]);
}

#[test]
fn names_the_files_the_same_when_the_repository_drops_the_prefixes_of_a_diff() {
    let dir = repository_with_file(b"one\n");
    dir.git(&["config", "diff.noprefix", "true"]);

    let panel = panel_of_head(&dir);

    assert_eq!(panel.banners, vec![banner_of("f.txt", Some(Change::New))]);
}

#[test]
fn a_conflicting_merge_opens_a_banner_for_the_conflicting_file_alone_while_the_list_has_more() {
    let dir = repository_with_file(b"one\n");
    dir.git(&["switch", "-q", "-c", "side"]);
    fs::write(dir.path().join("f.txt"), b"side\n").unwrap();
    fs::write(dir.path().join("a.txt"), b"a\nb\n").unwrap();
    dir.git(&["add", "."]);
    dir.git(&["commit", "-q", "-m", "side"]);
    dir.git(&["switch", "-q", "main"]);
    fs::write(dir.path().join("f.txt"), b"main\n").unwrap();
    dir.git(&["commit", "-q", "-am", "main"]);
    dir.git(&["merge", "-q", "--no-ff", "-X", "ours", "-m", "merge", "side"]);
    fs::write(dir.path().join("f.txt"), b"both\n").unwrap();
    dir.git(&["commit", "-q", "--amend", "-a", "--no-edit"]);

    let panel = panel_of_head(&dir);

    assert_eq!(panel.banners, vec![banner_of("f.txt", None)]);
    assert_eq!(panel.files, vec![counted("a.txt", Some((2, 0))), counted("f.txt", Some((1, 1)))]);
}

#[test]
fn emits_no_escape_sequence_when_the_repository_forces_colour() {
    let dir = repository_with_file(b"one\ntwo\n");
    dir.git(&["config", "color.ui", "always"]);

    let lines = shown_lines(&shown(dir.path(), &head_hash(&dir)));

    assert!(!lines.iter().any(|line| line.contains('\x1b')));
    assert!(lines.iter().any(|line| line.contains("+one")));
}

#[test]
fn replaces_a_byte_that_is_not_utf8() {
    let dir = repository_with_file(b"caf\xe9\n");

    let lines = shown_lines(&shown(dir.path(), &head_hash(&dir)));

    assert!(lines.contains(&"+caf\u{fffd}".to_string()));
}

#[test]
fn reads_the_combined_diff_of_a_merge_commit() {
    let dir = repository_with_file(b"one\ntwo\nthree\n");
    dir.git(&["switch", "-q", "-c", "side"]);
    fs::write(dir.path().join("f.txt"), b"ONE\ntwo\nthree\n").unwrap();
    dir.git(&["commit", "-q", "-am", "side"]);
    dir.git(&["switch", "-q", "main"]);
    fs::write(dir.path().join("f.txt"), b"one\ntwo\nTHREE\n").unwrap();
    dir.git(&["commit", "-q", "-am", "main"]);
    dir.git(&["merge", "-q", "--no-ff", "-m", "merge", "side"]);
    fs::write(dir.path().join("f.txt"), b"ONE\ntwo\nTHREE\nconflict-free edit\n").unwrap();
    dir.git(&["commit", "-q", "--amend", "-a", "--no-edit"]);

    let lines = shown_lines(&shown(dir.path(), &head_hash(&dir)));

    assert!(lines.iter().any(|line| line.starts_with("diff --cc f.txt")));
    assert!(lines.iter().any(|line| line.starts_with("@@@ ")));
}

fn repository_of_lines(count: usize) -> TempDir {
    let numbered: String = (0..count).map(|number| format!("{number}\n")).collect();

    repository_with_file(numbered.as_bytes())
}

#[test]
fn stops_at_ten_thousand_lines_and_says_the_diff_is_truncated() {
    let dir = repository_of_lines(10_050);

    let events = shown(dir.path(), &head_hash(&dir));

    assert_eq!(shown_lines(&events).len(), 10_000);
    assert!(matches!(&events[events.len() - 2..], [Shown::Truncated(notice), Shown::Done] if notice == "diff truncated at 10,000 lines"));
}

#[test]
fn a_commit_of_more_files_than_the_limit_has_a_partial_count() {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    for number in 0..10_050 {
        fs::write(dir.path().join(number.to_string()), b"x\n").unwrap();
    }
    dir.git(&["add", "."]);
    dir.git(&["commit", "-q", "-m", "subject"]);

    let panel = panel_of_head(&dir);

    assert!(matches!(rows(&panel, 80).next(), Some(Row::PartialCount(9998))));
}

#[test]
fn a_commit_whose_diff_alone_is_truncated_keeps_its_total() {
    let dir = repository_of_lines(10_050);

    let panel = panel_of_head(&dir);

    assert!(rows(&panel, 80).any(|row| matches!(row, Row::Total(files) if files.len() == 1)));
}

#[test]
fn does_not_truncate_a_diff_of_exactly_ten_thousand_lines() {
    let one = repository_of_lines(1);
    let overhead = shown_lines(&shown(one.path(), &head_hash(&one))).len() - 1;
    let dir = repository_of_lines(10_000 - overhead);

    let events = shown(dir.path(), &head_hash(&dir));

    assert_eq!(shown_lines(&events).len(), 10_000);
    assert!(!events.iter().any(|event| matches!(event, Shown::Truncated(_))));
}

#[test]
fn an_unknown_hash_ends_with_gits_message() {
    let dir = repository_with_file(b"x\n");

    let events = shown(dir.path(), &"0".repeat(40));

    let Some(Shown::Failed(message)) = events.last() else {
        panic!("expected Failed");
    };
    assert!(message.contains("bad object"));
}

#[test]
fn stopping_the_reader_closes_the_channel_before_git_has_sent_the_whole_diff() {
    let dir = repository_of_lines(500_000);
    let reader = start_show(dir.path(), &head_hash(&dir)).unwrap();

    reader.stop();
    let rest = collect_within(reader.events, Duration::from_secs(10));

    assert!(rest.iter().all(|event| matches!(event, Shown::Lines(_))));
    assert!(shown_lines(&rest).len() < 10_001);
}

fn collect_within(events: Receiver<Shown>, timeout: Duration) -> Vec<Shown> {
    let deadline = Instant::now() + timeout;
    let mut collected = Vec::new();
    while let Ok(event) = events.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        collected.push(event);
    }
    assert!(
        matches!(events.try_recv(), Err(TryRecvError::Disconnected)),
        "the channel did not close within {timeout:?}"
    );

    collected
}

#[test]
fn reads_the_first_batch_of_256_lines_then_the_rest() {
    let dir = repository_of_lines(600);

    let sizes: Vec<usize> = shown(dir.path(), &head_hash(&dir))
        .iter()
        .filter_map(|event| match event {
            Shown::Lines(lines) => Some(lines.len()),
            _ => None,
        })
        .collect();

    assert_eq!(sizes[0], 256);
    assert!(sizes.len() > 1);
}

#[test]
fn does_not_run_the_textconv_program_a_repository_sets_and_shows_the_raw_diff() {
    let dir = repository_with_file(b"one\n");
    let witness_dir = TempDir::new();
    let witness = witness_dir.path().join("ran");
    let script = common::trap_script(witness_dir.path(), &witness);
    fs::write(dir.path().join(".gitattributes"), "* diff=x\n").unwrap();
    dir.git(&["config", "diff.x.textconv", script.to_str().unwrap()]);
    fs::write(dir.path().join("f.txt"), b"one\ntwo\n").unwrap();
    dir.git(&["commit", "-q", "-a", "-m", "second"]);

    let events = shown(dir.path(), &head_hash(&dir));

    assert!(!witness.exists());
    assert!(shown_lines(&events).iter().any(|line| line == "+two"));
}

#[test]
fn does_not_fetch_a_missing_blob_nor_run_the_upload_pack_program() {
    let source = repository_with_file(b"one\n");
    source.git(&["config", "uploadpack.allowFilter", "true"]);
    source.git(&["config", "uploadpack.allowAnySHA1InWant", "true"]);
    let clone = TempDir::new();
    let url = format!("file://{}", source.path().display());
    clone.git(&["clone", "-q", "--no-checkout", "--filter=blob:none", &url, "."]);
    let witness_dir = TempDir::new();
    let witness = witness_dir.path().join("ran");
    let script = common::trap_script(witness_dir.path(), &witness);
    clone.git(&["config", "remote.origin.uploadpack", script.to_str().unwrap()]);

    let events = shown(clone.path(), &head_hash(&clone));

    assert!(!witness.exists());
    assert!(matches!(events.last(), Some(Shown::Failed(_))));
}

#[test]
fn does_not_run_the_signature_program_a_repository_sets_when_showing_a_signed_commit() {
    let dir = TempDir::new();
    let witness_dir = TempDir::new();
    let witness = witness_dir.path().join("ran");
    let script = common::trap_script(witness_dir.path(), &witness);
    let hash = common::signed_commit(&dir);
    dir.git(&["config", "log.showSignature", "true"]);
    dir.git(&["config", "gpg.program", script.to_str().unwrap()]);

    let events = shown(dir.path(), &hash);

    assert!(!witness.exists());
    assert!(matches!(events.last(), Some(Shown::Done)));
}

#[test]
fn a_git_that_writes_more_than_a_pipe_holds_on_stderr_does_not_block_the_diff() {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    let attributes: String = (0..5000).map(|index| format!("*.txt bad/attr{index}\n")).collect();
    fs::write(dir.path().join(".gitattributes"), attributes).unwrap();
    fs::write(dir.path().join("f.txt"), b"one\n").unwrap();
    dir.git(&["add", "."]);
    dir.git(&["commit", "-q", "-m", "subject"]);

    let events = collect_within(start_show(dir.path(), &head_hash(&dir)).unwrap().events, Duration::from_secs(10));

    assert!(shown_lines(&events).iter().any(|line| line == "+one"));
    assert!(matches!(events.last(), Some(Shown::Done)));
}

#[test]
fn cuts_a_line_of_a_diff_at_64_kb_and_says_so() {
    let dir = repository_with_file(&[b"a".repeat(200_000), b"\n".to_vec()].concat());
    let events = collect_within(start_show(dir.path(), &head_hash(&dir)).unwrap().events, Duration::from_secs(10));

    let lines = shown_lines(&events);

    let cut: Vec<_> = lines.iter().filter(|line| line.starts_with("+aaa")).collect();
    assert_eq!(cut.len(), 1);
    assert!(cut[0].ends_with("[line truncated]"));
    assert!(lines.iter().all(|line| line.len() < 65_600));
    assert!(matches!(events.last(), Some(Shown::Done)));
}
