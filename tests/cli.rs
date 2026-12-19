mod common;

use std::process::Command;

use common::TempDir;

#[test]
fn glog_outside_a_repository_fails_with_gits_message() {
    let dir = TempDir::new();

    let output = Command::new(env!("CARGO_BIN_EXE_glog"))
        .current_dir(dir.path())
        .env_remove("GIT_DIR")
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("not a git repository"));
}

#[test]
fn glog_in_a_repository_without_commit_fails_with_its_own_message() {
    let dir = TempDir::new();
    dir.git(&["init"]);

    let output = Command::new(env!("CARGO_BIN_EXE_glog"))
        .current_dir(dir.path())
        .env_remove("GIT_DIR")
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("no commits"));
}

#[test]
fn glog_in_a_repository_with_a_commit_does_not_report_an_empty_history() {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    dir.git(&["commit", "-q", "--allow-empty", "-m", "first"]);

    let output = Command::new(env!("CARGO_BIN_EXE_glog"))
        .current_dir(dir.path())
        .env_remove("GIT_DIR")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();

    assert!(!String::from_utf8_lossy(&output.stderr).contains("no commits"));
}

fn run_outside_a_repository(args: &[&str]) -> std::process::Output {
    let dir = TempDir::new();

    Command::new(env!("CARGO_BIN_EXE_glog"))
        .current_dir(dir.path())
        .env_remove("GIT_DIR")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn version_flags_print_the_manifest_version_on_stdout() {
    for flag in ["--version", "-V"] {
        let output = run_outside_a_repository(&[flag]);

        assert!(output.status.success(), "{flag}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            format!("glog {}\n", env!("CARGO_PKG_VERSION")),
            "{flag}"
        );
    }
}

#[test]
fn an_unknown_argument_fails_with_code_2_and_a_message_on_stderr() {
    let output = run_outside_a_repository(&["--bogus"]);

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("--bogus"));
}

#[test]
fn help_flags_print_usage_description_and_keys_on_stdout() {
    for flag in ["--help", "-h"] {
        let output = run_outside_a_repository(&[flag]);
        let stdout = String::from_utf8_lossy(&output.stdout);

        assert!(output.status.success(), "{flag}");
        for expected in [
            "Usage: glog",
            "A coloured git log graph for the terminal that never changes the repository",
            "j       Move the selection down, or scroll the diff down with the panel open",
            "k       Move the selection up, or scroll the diff up with the panel open",
            "h       Scroll the graph left, or the diff left with the panel open",
            "l       Scroll the graph right, or the diff right with the panel open",
            "g       Select the first commit, or scroll to the top of the diff",
            "G       Select the last loaded commit, or scroll to the bottom of the diff",
            "Ctrl+d  Move the selection down half a page, or scroll the diff down half a page",
            "Ctrl+u  Move the selection up half a page, or scroll the diff up half a page",
            "/       Search for a commit",
            "n       Select the next match",
            "N       Select the previous match",
            "Enter   Open the detail panel on the selected commit, or close it",
            "J       Move the selection down with the panel open",
            "K       Move the selection up with the panel open",
            "y       Copy the hash of the selected commit",
            "Esc     Close the input or the panel, or clear the search",
            "q       Quit",
            "Ctrl+C",
        ] {
            assert!(stdout.contains(expected), "{flag}: {expected:?} in {stdout}");
        }
    }
}

#[test]
fn help_describes_stack_with_and_without_a_value() {
    let output = run_outside_a_repository(&["--help"]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(stdout.contains("--stack [<HEAD>]"), "{stdout}");
    assert!(
        stdout
            .contains("Show the commits of a branch that its remote default branch does not have, like `--stack feature`, or of HEAD with no value"),
        "{stdout}"
    );
}

#[test]
fn help_describes_the_positional_revisions() {
    let output = run_outside_a_repository(&["--help"]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(stdout.contains("Usage: glog [OPTIONS] [REVISIONS]..."), "{stdout}");
    assert!(
        stdout.contains("Show only the commits these git revisions keep, like `feature ^main` or `main..feature`"),
        "{stdout}"
    );
}

fn readme_keys(readme: &str) -> Vec<String> {
    readme
        .lines()
        .filter_map(|line| line.strip_prefix("| `"))
        .filter_map(|rest| rest.split('`').next())
        .map(String::from)
        .collect()
}

fn help_keys(help: &str) -> Vec<String> {
    help.lines()
        .skip_while(|line| *line != "Keys:")
        .skip(1)
        .filter_map(|line| line.split_whitespace().next())
        .map(String::from)
        .collect()
}

#[test]
fn the_readme_key_table_lists_the_keys_of_the_help_in_the_same_order() {
    let readme = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/README.md")).unwrap();
    let output = run_outside_a_repository(&["--help"]);
    let help = String::from_utf8_lossy(&output.stdout);

    assert!(!help_keys(&help).is_empty(), "{help}");
    assert_eq!(readme_keys(&readme), help_keys(&help));
}

fn run_in(dir: &TempDir, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_glog"))
        .current_dir(dir.path())
        .env_remove("GIT_DIR")
        .stdin(std::process::Stdio::null())
        .args(args)
        .output()
        .unwrap()
}

fn two_branch_repository() -> TempDir {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    dir.git(&["commit", "-q", "--allow-empty", "-m", "first"]);
    dir.git(&["branch", "feature"]);

    dir
}

#[test]
fn a_filter_that_keeps_no_commit_fails_naming_its_revisions() {
    let dir = two_branch_repository();

    let output = run_in(&dir, &["feature", "^main"]);

    assert!(!output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stderr), "glog: no commits match feature ^main\n");
}

#[test]
fn an_unknown_revision_fails_with_gits_message_on_stderr() {
    let dir = two_branch_repository();

    let output = run_in(&dir, &["nosuchref"]);

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("nosuchref"));
}

#[test]
fn a_repository_without_commit_keeps_its_own_message_with_a_filter() {
    let dir = TempDir::new();
    dir.git(&["init", "-q"]);

    let output = run_in(&dir, &["HEAD"]);

    assert!(!output.status.success());
    assert!(!String::from_utf8_lossy(&output.stderr).contains("no commits match"));
}

#[test]
fn a_file_name_fails_with_gits_message_and_no_screen() {
    let dir = two_branch_repository();
    std::fs::write(dir.path().join("README.md"), "readme").unwrap();

    let output = run_in(&dir, &["README.md"]);

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("fatal: bad revision 'README.md'"));
}

#[test]
fn a_repository_without_commit_fails_with_gits_bad_revision_for_head() {
    let dir = TempDir::new();
    dir.git(&["init", "-q"]);

    let output = run_in(&dir, &["HEAD"]);

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("fatal: bad revision 'HEAD'"));
}

fn repository_with_a_remote_default_branch() -> TempDir {
    let dir = two_branch_repository();
    dir.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    dir.git(&["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main"]);

    dir
}

#[test]
fn a_stack_with_a_positional_revision_fails_with_code_2_and_a_usage_message() {
    let dir = repository_with_a_remote_default_branch();

    let output = run_in(&dir, &["--stack", "feature", "main"]);

    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("Usage: glog"));
}

#[test]
fn a_stack_that_keeps_no_commit_fails_naming_its_head() {
    let dir = repository_with_a_remote_default_branch();

    let output = run_in(&dir, &["--stack", "main"]);

    assert!(!output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stderr), "glog: no commits match stack main\n");
}

#[test]
fn a_stack_without_a_head_names_the_checked_out_branch() {
    let dir = repository_with_a_remote_default_branch();

    let output = run_in(&dir, &["--stack"]);

    assert!(!output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stderr), "glog: no commits match stack main\n");
}

#[test]
fn a_stack_without_a_head_names_the_short_hash_of_a_detached_head() {
    let dir = repository_with_a_remote_default_branch();
    dir.git(&["switch", "-q", "--detach"]);
    let hash = Command::new("git")
        .current_dir(dir.path())
        .args(["rev-parse", "--short=7", "HEAD"])
        .output()
        .unwrap();
    let hash = String::from_utf8(hash.stdout).unwrap();

    let output = run_in(&dir, &["--stack"]);

    assert_eq!(String::from_utf8_lossy(&output.stderr), format!("glog: no commits match stack {hash}"));
}

#[test]
fn a_stack_without_a_remote_default_branch_fails_with_gits_message() {
    let dir = two_branch_repository();

    let output = run_in(&dir, &["--stack", "feature"]);

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("origin/HEAD"));
}
