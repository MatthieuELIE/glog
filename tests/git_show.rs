mod common;

use common::TempDir;
use glog::{panel::Shown, read::start_show};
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
    assert!(position("body text") < position("f.txt | 2 ++"));
    assert!(position("f.txt | 2 ++") < position("diff --git a/f.txt b/f.txt"));
    assert!(position("diff --git a/f.txt b/f.txt") < position("+one"));
    assert!(matches!(events.last(), Some(Shown::Done)));
    assert!(!lines.iter().any(|line| line.contains("subject")));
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

    let lines = shown_lines(&events);
    assert_eq!(lines.len(), 10_001);
    assert_eq!(lines.last().unwrap(), "diff truncated at 10,000 lines");
    assert!(matches!(events.last(), Some(Shown::Done)));
}

#[test]
fn does_not_truncate_a_diff_of_exactly_ten_thousand_lines() {
    let one = repository_of_lines(1);
    let overhead = shown_lines(&shown(one.path(), &head_hash(&one))).len() - 1;
    let dir = repository_of_lines(10_000 - overhead);

    let lines = shown_lines(&shown(dir.path(), &head_hash(&dir)));

    assert_eq!(lines.len(), 10_000);
    assert_ne!(lines.last().unwrap(), "diff truncated at 10,000 lines");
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
