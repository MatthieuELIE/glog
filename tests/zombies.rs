mod common;

use common::TempDir;
use glog::read::start_show;
use std::{
    fs,
    process::Command,
    thread,
    time::{Duration, Instant},
};

fn children_other_than_ps() -> Vec<String> {
    let output = Command::new("ps").args(["-A", "-o", "ppid=,stat=,comm="]).output().unwrap();
    let me = std::process::id().to_string();

    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| line.split_whitespace().next() == Some(me.as_str()))
        .filter(|line| !line.ends_with("ps"))
        .collect()
}

fn wait_for_no_child(timeout: Duration) -> Vec<String> {
    let deadline = Instant::now() + timeout;
    loop {
        let children = children_other_than_ps();
        if children.is_empty() || Instant::now() >= deadline {
            return children;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_diff_dropped_while_git_still_writes_leaves_no_zombie_child() {
    let dir = TempDir::new();
    dir.git(&["init", "-q", "-b", "main"]);
    let numbered: String = (0..500_000).map(|number| format!("{number}\n")).collect();
    fs::write(dir.path().join("f.txt"), numbered).unwrap();
    dir.git(&["add", "f.txt"]);
    dir.git(&["commit", "-q", "-m", "subject"]);
    let hash = dir.git_output(&["rev-parse", "HEAD"]).trim().to_string();

    let reader = start_show(dir.path(), &hash).unwrap();
    reader.events.recv_timeout(Duration::from_secs(10)).unwrap();
    drop(reader);

    let left = wait_for_no_child(Duration::from_secs(10));
    assert!(left.is_empty(), "children still there after 10s: {left:?}");
}
