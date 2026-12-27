#![allow(dead_code)]

use std::{
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicU32, Ordering},
};

static COUNTER: AtomicU32 = AtomicU32::new(0);

pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Self {
        let id = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!("glog-test-{}-{id}", std::process::id()));
        fs::create_dir_all(&path).unwrap();

        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn git(&self, args: &[&str]) {
        self.git_output(args);
    }

    pub fn git_output(&self, args: &[&str]) -> String {
        stdout_of(args, isolated_git(&self.0).args(args).output().unwrap())
    }

    /// Feeds `input` to git's stdin and returns its stdout.
    pub fn git_output_with_input(&self, args: &[&str], input: &str) -> String {
        let mut child = isolated_git(&self.0)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();

        let written = child.stdin.take().unwrap().write_all(input.as_bytes());
        let output = child.wait_with_output().unwrap();

        // Checked before `written`: when git exits early, its stderr says more than the broken pipe.
        let stdout = stdout_of(args, output);
        written.unwrap();

        stdout
    }
}

fn stdout_of(args: &[&str], output: Output) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "git {args:?} failed: {stdout}{stderr}");

    String::from_utf8(output.stdout).unwrap()
}

pub const INHERITED_GIT_VARIABLES: [&str; 3] = ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"];

pub fn isolated_git(dir: &Path) -> Command {
    let mut command = Command::new("git");
    command.current_dir(dir).args(["-c", "user.name=Ann", "-c", "user.email=ann@example.com"]);
    for name in INHERITED_GIT_VARIABLES {
        command.env_remove(name);
    }

    command
}

pub fn signed_commit(dir: &TempDir) -> String {
    dir.git(&["init", "-q", "-b", "main"]);
    dir.git(&["commit", "-q", "--allow-empty", "-m", "signed"]);
    let raw = dir.git_output(&["cat-file", "commit", "HEAD"]);
    let signature = "\ngpgsig -----BEGIN PGP SIGNATURE-----\n \n abc\n -----END PGP SIGNATURE-----\n\n";
    let signed = raw.replacen("\n\n", signature, 1);
    let hash = dir
        .git_output_with_input(&["hash-object", "-t", "commit", "-w", "--stdin"], &signed)
        .trim()
        .to_string();
    dir.git(&["update-ref", "refs/heads/main", &hash]);

    hash
}

pub fn trap_script(dir: &Path, witness: &Path) -> PathBuf {
    let script = dir.join("trap.sh");
    fs::write(&script, format!("#!/bin/sh\ntouch '{}'\nexit 1\n", witness.display())).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();

    script
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
