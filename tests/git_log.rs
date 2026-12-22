mod common;

use common::TempDir;
use glog::{
    history::{History, Identity},
    parse::{Commit, RefKind},
    read::{Loaded, identity, stack_revisions, start},
};
use std::{
    path::Path,
    sync::mpsc::{Receiver, TryRecvError},
    time::{Duration, Instant},
};

fn events(dir: &Path) -> Vec<Loaded> {
    events_of(dir, &[])
}

fn events_of(dir: &Path, revisions: &[&str]) -> Vec<Loaded> {
    let revisions: Vec<String> = revisions.iter().map(|revision| revision.to_string()).collect();
    let reader = start(dir, &revisions).unwrap();

    reader.events.iter().collect()
}

fn read_commits(dir: &Path) -> Vec<Commit> {
    commits_of(events(dir))
}

#[test]
fn reads_commits_of_every_ref_and_finds_head_in_real_refs() {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    dir.git(&["commit", "-q", "--allow-empty", "-m", "on main"]);
    dir.git(&["switch", "-q", "-c", "other"]);
    dir.git(&["commit", "-q", "--allow-empty", "-m", "on other"]);
    dir.git(&["tag", "v1"]);
    dir.git(&["switch", "-q", "main"]);

    let commits = read_commits(dir.path());

    assert_eq!(commits.len(), 2);
    let head: Vec<_> = commits
        .iter()
        .filter(|commit| commit.refs.iter().any(|r| r.kind == RefKind::HeadBranch))
        .collect();
    assert_eq!(head.len(), 1);
    assert_eq!(head[0].subject, "on main");
}

fn badges(commit: &glog::parse::Commit) -> Vec<(RefKind, &str)> {
    commit.refs.iter().map(|r| (r.kind, r.name.as_str())).collect()
}

#[test]
fn reads_local_branches_remote_branches_tags_and_head_from_real_refs() {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    dir.git(&["commit", "-q", "--allow-empty", "-m", "first"]);
    dir.git(&["tag", "v1"]);
    dir.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    dir.git(&["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main"]);
    dir.git(&["branch", "feature/x"]);

    let commits = read_commits(dir.path());
    let mut found = badges(&commits[0]);

    assert_eq!(found[0], (RefKind::HeadBranch, "main"));
    found.sort_by_key(|(_, name)| *name);
    assert_eq!(
        found,
        [
            (RefKind::Local, "feature/x"),
            (RefKind::HeadBranch, "main"),
            (RefKind::Remote, "origin/main"),
            (RefKind::Tag, "v1"),
        ]
    );
}

#[test]
fn reads_a_detached_head_as_a_head_badge_alone() {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    dir.git(&["commit", "-q", "--allow-empty", "-m", "first"]);
    dir.git(&["checkout", "-q", "--detach"]);

    let commits = read_commits(dir.path());

    assert_eq!(badges(&commits[0]), [(RefKind::Head, "HEAD"), (RefKind::Local, "main")]);
}

#[test]
fn reads_real_commits_of_a_linear_repository() {
    let dir = TempDir::new();
    dir.git(&["init", "-q"]);
    dir.git(&["commit", "-q", "--allow-empty", "-m", "first\n\nbody"]);
    dir.git(&["commit", "-q", "--allow-empty", "-m", "second"]);

    let commits = read_commits(dir.path());

    let subjects: Vec<_> = commits.iter().map(|commit| commit.subject.as_str()).collect();
    assert_eq!(subjects, ["second", "first"]);
    assert!(commits.iter().all(|commit| commit.hash.len() == 40));
    assert!(commits.iter().all(|commit| commit.time > 0));
    assert!(commits.iter().all(|commit| commit.author == "Ann"));
}

fn commit_repository_of(count: usize) -> TempDir {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    let stream: String = (0..count)
        .map(|n| {
            format!(
                "commit refs/heads/main\ncommitter Ann <ann@example.com> {} +0000\ndata 2\nc{}\n\n",
                1_000_000 + n,
                n % 10
            )
        })
        .collect();
    fast_import(&dir, &stream);

    dir
}

fn fast_import(dir: &TempDir, stream: &str) {
    let status = common::isolated_git(dir.path())
        .args(["fast-import", "--quiet"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            child.stdin.take().unwrap().write_all(stream.as_bytes())?;
            child.wait()
        })
        .unwrap();
    assert!(status.success());
}

fn rev_parse(dir: &TempDir, rev: &str) -> String {
    dir.git_output(&["rev-parse", rev]).trim_end().to_string()
}

#[test]
fn reads_the_author_name_and_date_of_a_commit_whose_committer_differs() {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    fast_import(
        &dir,
        "commit refs/heads/main\nauthor Ann <ann@example.com> 1000000 +0000\n\
         committer Bob <bob@example.com> 2000000 +0000\ndata 2\nc1\n\n",
    );

    let commits = read_commits(dir.path());

    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0].author, "Ann");
    assert_eq!(commits[0].time, 1_000_000);
}

#[test]
fn history_gives_the_full_hash_of_each_commit_even_when_two_share_their_short_hash() {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    fast_import(
        &dir,
        "commit refs/heads/a\ncommitter Ann <ann@example.com> 1000000 +0000\ndata 6\nc7221\n\n\
         commit refs/heads/b\ncommitter Ann <ann@example.com> 1000000 +0000\ndata 7\nc22996\n\n",
    );
    let mut history = History::default();
    read_commits(dir.path()).into_iter().for_each(|commit| history.push(commit));

    let mut found: Vec<String> = (0..history.len()).map(|row| history.full_hash(row)).collect();
    found.sort();
    let mut expected = vec![rev_parse(&dir, "a"), rev_parse(&dir, "b")];
    expected.sort();

    assert_eq!(history.short_hash(0), history.short_hash(1));
    assert_eq!(found, expected);
}

fn event_sizes(dir: &Path) -> Vec<String> {
    events(dir)
        .iter()
        .map(|event| match event {
            Loaded::Commits(commits) => commits.len().to_string(),
            Loaded::Done => "done".to_string(),
            Loaded::Failed(message) => message.clone(),
        })
        .collect()
}

#[test]
fn reads_three_hundred_commits_as_a_first_batch_of_256_then_the_rest_then_done() {
    let dir = commit_repository_of(300);

    assert_eq!(event_sizes(dir.path()), ["256", "44", "done"]);
}

#[test]
fn reads_the_commits_after_the_first_batch_in_batches_of_4096() {
    let dir = commit_repository_of(4400);

    assert_eq!(event_sizes(dir.path()), ["256", "4096", "48", "done"]);
}

#[test]
fn reading_outside_a_repository_starts_with_gits_message() {
    let dir = TempDir::new();

    let first = start(dir.path(), &[]).unwrap().events.recv().unwrap();

    let Loaded::Failed(message) = first else {
        panic!("expected Failed");
    };
    assert!(message.contains("not a git repository"));
}

#[test]
fn stopping_the_reader_closes_the_channel_before_git_has_sent_every_commit() {
    let total = 100_000;
    let dir = commit_repository_of(total);
    let reader = start(dir.path(), &[]).unwrap();

    reader.stop();
    let rest = collect_within(reader.events, Duration::from_secs(10));

    assert!(rest.iter().all(|event| matches!(event, Loaded::Commits(_))));
    assert!(commits_of(rest).len() < total);
}

fn collect_within(events: Receiver<Loaded>, timeout: Duration) -> Vec<Loaded> {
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

fn identity_of(dir: &Path) -> Identity {
    identity(dir).unwrap()
}

fn folder_name(dir: &Path) -> String {
    dir.file_name().unwrap().to_string_lossy().into_owned()
}

#[test]
fn reads_the_folder_name_and_the_branch_of_a_repository() {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);

    let found = identity_of(dir.path());

    assert_eq!(found.name, folder_name(dir.path()));
    assert_eq!(found.branch, "main");
}

#[test]
fn reads_the_root_name_from_a_subfolder() {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    let sub = dir.path().join("a").join("b");
    std::fs::create_dir_all(&sub).unwrap();

    assert_eq!(identity_of(&sub).name, folder_name(dir.path()));
}

#[test]
fn reads_the_main_repository_name_from_a_linked_worktree() {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    dir.git(&["commit", "-q", "--allow-empty", "-m", "first"]);
    let linked = TempDir::new();
    let path = linked.path().join("linked-folder");
    dir.git(&["worktree", "add", "-q", "-b", "side", path.to_str().unwrap()]);

    let found = identity_of(&path);

    assert_eq!(found.name, folder_name(dir.path()));
    assert_eq!(found.branch, "side");
}

#[test]
fn reads_a_bare_repository_name_without_its_git_suffix() {
    let dir = TempDir::new();
    let bare = dir.path().join("foo.git");
    dir.git(&["init", "-q", "--bare", "-b", "main", bare.to_str().unwrap()]);

    let found = identity_of(&bare);

    assert_eq!(found.name, "foo");
    assert_eq!(found.branch, "main");
}

#[test]
fn reads_the_first_seven_characters_of_the_hash_of_a_detached_head() {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    dir.git(&["commit", "-q", "--allow-empty", "-m", "first"]);
    dir.git(&["tag", "v1"]);
    dir.git(&["checkout", "-q", "--detach"]);
    let hash = rev_parse(&dir, "HEAD");

    assert_eq!(identity_of(dir.path()).branch, hash[..7]);
}

#[test]
fn reads_the_name_of_a_branch_without_commit_while_other_refs_have_some() {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    dir.git(&["commit", "-q", "--allow-empty", "-m", "first"]);
    dir.git(&["switch", "-q", "--orphan", "fresh"]);

    assert_eq!(identity_of(dir.path()).branch, "fresh");
}

#[test]
fn an_invisible_format_character_in_the_branch_of_head_becomes_its_code_point() {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "a\u{202e}b"]);

    assert_eq!(identity_of(dir.path()).branch, "a<U+202E>b");
}

#[test]
fn reading_the_identity_outside_a_repository_gives_gits_message() {
    let dir = TempDir::new();

    let message = identity(dir.path()).unwrap_err();

    assert!(message.contains("not a git repository"));
}

fn filter_repository() -> TempDir {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    dir.git(&["commit", "-q", "--allow-empty", "-m", "on main"]);
    dir.git(&["switch", "-q", "-c", "feature"]);
    dir.git(&["commit", "-q", "--allow-empty", "-m", "feature one"]);
    dir.git(&["commit", "-q", "--allow-empty", "-m", "feature two"]);
    dir.git(&["tag", "v1"]);
    dir.git(&["branch", "other"]);
    dir.git(&["switch", "-q", "main"]);
    dir.git(&["commit", "-q", "--allow-empty", "-m", "main again"]);

    dir
}

fn commits_of(events: Vec<Loaded>) -> Vec<Commit> {
    events
        .into_iter()
        .flat_map(|event| match event {
            Loaded::Commits(commits) => commits,
            _ => Vec::new(),
        })
        .collect()
}

#[test]
fn reads_each_commit_before_all_its_parents_when_dates_are_shifted() {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    fast_import(
        &dir,
        "commit refs/heads/main\ncommitter Ann <ann@example.com> 1000000 +0000\ndata 4\nroot\n\n\
         commit refs/heads/main\nmark :1\ncommitter Ann <ann@example.com> 3000000 +0000\ndata 2\nm1\n\n\
         commit refs/heads/main\ncommitter Ann <ann@example.com> 900000 +0000\ndata 2\nm2\n\n\
         commit refs/heads/side\ncommitter Ann <ann@example.com> 2000000 +0000\ndata 2\ns1\nfrom :1\n\n\
         commit refs/heads/side\ncommitter Ann <ann@example.com> 4000000 +0000\ndata 2\ns2\n\n",
    );

    assert_eq!(subjects_of(dir.path(), &[]), ["s2", "s1", "m2", "m1", "root"]);
}

fn subjects_of(dir: &Path, revisions: &[&str]) -> Vec<String> {
    commits_of(events_of(dir, revisions)).into_iter().map(|commit| commit.subject).collect()
}

#[test]
fn revisions_keep_only_the_commits_they_select() {
    let dir = filter_repository();

    assert_eq!(subjects_of(dir.path(), &["feature", "^main"]), ["feature two", "feature one"]);
    assert_eq!(subjects_of(dir.path(), &["main..feature"]), ["feature two", "feature one"]);
}

#[test]
fn no_revision_reads_every_commit() {
    let dir = filter_repository();

    assert_eq!(subjects_of(dir.path(), &[]).len(), 4);
}

#[test]
fn a_kept_commit_shows_the_badges_of_refs_that_were_not_chosen() {
    let dir = filter_repository();

    let commits = commits_of(events_of(dir.path(), &["main..feature"]));
    let mut found = badges(&commits[0]);
    found.sort_by_key(|(_, name)| *name);

    assert_eq!(found, [(RefKind::Local, "feature"), (RefKind::Local, "other"), (RefKind::Tag, "v1")]);
}

#[test]
fn an_unknown_revision_fails_with_gits_message() {
    let dir = filter_repository();

    let events = events_of(dir.path(), &["nosuchref"]);

    let Some(Loaded::Failed(message)) = events.last() else {
        panic!("expected Failed");
    };
    assert!(message.contains("nosuchref"), "{message}");
}

#[test]
fn a_revision_shaped_like_an_option_writes_no_file() {
    let dir = filter_repository();
    let target = dir.path().join("written");
    let option = format!("--output={}", target.display());

    let events = events_of(dir.path(), &[&option]);

    assert!(!target.exists());
    assert!(matches!(events.last(), Some(Loaded::Failed(_))));
}

fn stack_subjects(dir: &Path, head: &str) -> Vec<String> {
    let revisions = stack_revisions(dir, head).unwrap();
    let reader = start(dir, &revisions).unwrap();

    commits_of(reader.events.iter().collect())
        .into_iter()
        .map(|commit| commit.subject)
        .collect()
}

fn commit(dir: &TempDir, subject: &str) {
    dir.git(&["commit", "-q", "--allow-empty", "-m", subject]);
}

fn repository_with_a_remote_default_branch() -> TempDir {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    commit(&dir, "m1");
    commit(&dir, "m2");
    dir.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    dir.git(&["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main"]);
    dir.git(&["reset", "-q", "--hard", "HEAD~1"]);
    dir.git(&["switch", "-q", "-c", "feature", "origin/main"]);
    commit(&dir, "f1");
    commit(&dir, "f2");
    dir.git(&["switch", "-q", "main"]);

    dir
}

#[test]
fn the_stack_of_a_head_keeps_its_commits_and_none_of_the_remote_default_branch() {
    let dir = repository_with_a_remote_default_branch();

    assert_eq!(stack_subjects(dir.path(), "feature"), ["f2", "f1"]);
}

#[test]
fn the_stack_excludes_the_remote_ref_and_not_a_local_branch_that_lags_behind_it() {
    let dir = repository_with_a_remote_default_branch();

    assert!(!stack_subjects(dir.path(), "feature").contains(&"m2".to_string()));
}

#[test]
fn the_stack_of_a_branch_started_from_another_shows_the_commits_of_that_one_too() {
    let dir = repository_with_a_remote_default_branch();
    dir.git(&["switch", "-q", "feature"]);
    dir.git(&["switch", "-q", "-c", "b"]);
    commit(&dir, "b1");

    assert_eq!(stack_subjects(dir.path(), "b"), ["b1", "f2", "f1"]);
}

#[test]
fn the_stack_of_head_is_the_stack_of_the_checked_out_branch() {
    let dir = repository_with_a_remote_default_branch();
    dir.git(&["switch", "-q", "feature"]);

    assert_eq!(stack_subjects(dir.path(), "HEAD"), ["f2", "f1"]);
}

#[test]
fn the_stack_of_head_takes_a_detached_head_as_its_head() {
    let dir = repository_with_a_remote_default_branch();
    dir.git(&["switch", "-q", "--detach", "feature~1"]);

    assert_eq!(stack_subjects(dir.path(), "HEAD"), ["f1"]);
}

#[test]
fn the_stack_of_a_repository_without_a_remote_default_branch_fails_with_gits_message() {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    commit(&dir, "m1");

    let message = stack_revisions(dir.path(), "feature").unwrap_err();

    assert!(message.contains("refs/remotes/origin/HEAD"), "{message}");
}

#[test]
fn does_not_run_the_signature_program_a_repository_sets() {
    let dir = TempDir::new();
    let witness_dir = TempDir::new();
    let witness = witness_dir.path().join("ran");
    let script = common::trap_script(witness_dir.path(), &witness);
    common::signed_commit(&dir);
    dir.git(&["config", "log.showSignature", "true"]);
    dir.git(&["config", "gpg.program", script.to_str().unwrap()]);

    let commits = read_commits(dir.path());

    assert_eq!(commits.len(), 1);
    assert!(!witness.exists());
}

fn repository_with_a_branch_named_like_a_folder() -> TempDir {
    let dir = repository_with_a_remote_default_branch();
    std::fs::create_dir_all(dir.path().join("docs")).unwrap();
    std::fs::write(dir.path().join("docs").join("a.md"), "a").unwrap();
    std::fs::write(dir.path().join("README.md"), "readme").unwrap();
    dir.git(&["switch", "-q", "-c", "docs", "origin/main"]);
    commit(&dir, "d1");

    dir
}

#[test]
fn a_branch_named_like_a_folder_opens() {
    let dir = repository_with_a_branch_named_like_a_folder();

    assert_eq!(subjects_of(dir.path(), &["docs", "^origin/main"]), ["d1"]);
}

#[test]
fn the_stack_of_a_branch_named_like_a_folder_opens() {
    let dir = repository_with_a_branch_named_like_a_folder();

    assert_eq!(stack_subjects(dir.path(), "docs"), ["d1"]);
}

#[test]
fn a_file_name_is_not_a_revision_and_fails_with_gits_message() {
    let dir = repository_with_a_branch_named_like_a_folder();

    let events = events_of(dir.path(), &["README.md"]);

    let Some(Loaded::Failed(message)) = events.last() else {
        panic!("expected Failed");
    };
    assert!(message.contains("bad revision 'README.md'"), "{message}");
    assert!(commits_of(events).is_empty());
}

fn repository_with_a_dirty_file() -> TempDir {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    std::fs::write(dir.path().join("a.txt"), "one").unwrap();
    dir.git(&["add", "a.txt"]);
    dir.git(&["commit", "-q", "-m", "first"]);
    std::fs::write(dir.path().join("a.txt"), "two").unwrap();

    dir
}

#[test]
fn a_stash_adds_no_commit_to_the_history() {
    let dir = repository_with_a_dirty_file();
    dir.git(&["stash", "-q"]);

    assert_eq!(subjects_of(dir.path(), &[]), ["first"]);
}

#[test]
fn a_git_note_adds_no_commit_to_the_history() {
    let dir = repository_with_a_dirty_file();
    dir.git(&["notes", "add", "-m", "remark", "HEAD"]);

    assert_eq!(subjects_of(dir.path(), &[]), ["first"]);
}

#[test]
fn a_ref_that_is_no_branch_remote_or_tag_adds_no_commit_to_the_history() {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    dir.git(&["commit", "-q", "--allow-empty", "-m", "first"]);
    for reference in ["refs/pull/1/head", "refs/remotes/origin/side", "refs/tags/v1"] {
        dir.git(&["checkout", "-q", "--detach", "main"]);
        dir.git(&["commit", "-q", "--allow-empty", "-m", reference]);
        dir.git(&["update-ref", reference, "HEAD"]);
    }
    dir.git(&["checkout", "-q", "main"]);

    let mut subjects = subjects_of(dir.path(), &[]);
    subjects.sort();

    assert_eq!(subjects, ["first", "refs/remotes/origin/side", "refs/tags/v1"]);
}

#[test]
fn a_file_named_head_leaves_the_history_readable() {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    dir.git(&["commit", "-q", "--allow-empty", "-m", "first"]);
    std::fs::write(dir.path().join("HEAD"), "one").unwrap();

    assert_eq!(subjects_of(dir.path(), &[]), ["first"]);
}

#[test]
fn a_branch_without_commit_leaves_the_other_branches_in_the_history() {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    dir.git(&["commit", "-q", "--allow-empty", "-m", "first"]);
    dir.git(&["switch", "-q", "--orphan", "fresh"]);

    assert_eq!(subjects_of(dir.path(), &[]), ["first"]);
}

#[test]
fn a_detached_head_outside_any_branch_stays_in_the_history() {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    dir.git(&["commit", "-q", "--allow-empty", "-m", "first"]);
    dir.git(&["checkout", "-q", "--detach"]);
    dir.git(&["commit", "-q", "--allow-empty", "-m", "loose"]);

    assert_eq!(subjects_of(dir.path(), &[]), ["loose", "first"]);
}

#[test]
fn cuts_a_commit_subject_at_64_kb_and_says_so() {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    std::fs::write(dir.path().join("message"), "a".repeat(200_000)).unwrap();
    dir.git(&["commit", "-q", "--allow-empty", "-F", "message"]);
    dir.git(&["commit", "-q", "--allow-empty", "-m", "after"]);
    let reader = start(dir.path(), &[]).unwrap();

    let events = collect_within(reader.events, Duration::from_secs(10));

    let subjects: Vec<_> = commits_of(events).into_iter().map(|commit| commit.subject).collect();
    assert_eq!(subjects.len(), 2);
    assert_eq!(subjects[0], "after");
    assert!(subjects[1].ends_with("[line truncated]"));
    assert!(subjects[1].len() < 65_600);
}
