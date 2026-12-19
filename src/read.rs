use std::{
    io::{BufRead, BufReader, Read},
    path::Path,
    process::{Child, ChildStderr, ChildStdout, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::Duration,
};

use crate::{
    history::SHORT_HASH_WIDTH,
    parse::{Commit, parse_commit},
};

const LOG_FORMAT: &str = "--format=%H%x1f%P%x1f%D%x1f%at%x1f%an%x1f%s";
const FIRST_BATCH: usize = 256;
const BATCH: usize = 4096;
const MAX_DIFF_LINES: usize = 10_000;
const TRUNCATED: &str = "diff truncated at 10,000 lines";
const WAIT_POLL: Duration = Duration::from_millis(5);

pub enum Loaded {
    Commits(Vec<Commit>),
    Done,
    Failed(String),
}

#[derive(Clone, Debug)]
pub enum Shown {
    Lines(Vec<String>),
    Done,
    Failed(String),
}

pub struct Reader<E = Loaded> {
    pub events: Receiver<E>,
    child: Arc<Mutex<Child>>,
    stopped: Arc<AtomicBool>,
}

impl<E> Reader<E> {
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
        }
    }
}

fn batch_size(sent: usize) -> usize {
    if sent == 0 {
        return FIRST_BATCH;
    }

    BATCH
}

fn stream_commits(stdout: impl Read, events: &Sender<Loaded>) -> bool {
    let mut lines = BufReader::new(stdout);
    let mut line = Vec::new();
    let mut batch = Vec::new();
    let mut sent = 0;

    loop {
        line.clear();
        match lines.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let text = String::from_utf8_lossy(&line);
        if let Some(commit) = parse_commit(text.trim_end_matches('\n')) {
            batch.push(commit);
        }
        if batch.len() >= batch_size(sent) {
            sent += batch.len();
            if events.send(Loaded::Commits(std::mem::take(&mut batch))).is_err() {
                return false;
            }
        }
    }

    batch.is_empty() || events.send(Loaded::Commits(batch)).is_ok()
}

enum Streamed {
    Complete,
    Truncated,
    Gone,
}

fn stream_lines(stdout: impl Read, events: &Sender<Shown>) -> Streamed {
    let mut lines = BufReader::new(stdout);
    let mut line = Vec::new();
    let mut batch = Vec::new();
    let mut sent = 0;

    loop {
        line.clear();
        match lines.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        if sent + batch.len() == MAX_DIFF_LINES {
            batch.push(TRUNCATED.to_string());

            if events.send(Shown::Lines(batch)).is_err() {
                return Streamed::Gone;
            }

            return Streamed::Truncated;
        }
        batch.push(String::from_utf8_lossy(&line).trim_end_matches('\n').to_string());
        if batch.len() >= batch_size(sent) {
            sent += batch.len();
            if events.send(Shown::Lines(std::mem::take(&mut batch))).is_err() {
                return Streamed::Gone;
            }
        }
    }

    if batch.is_empty() || events.send(Shown::Lines(batch)).is_ok() {
        return Streamed::Complete;
    }

    Streamed::Gone
}

fn finish(child: &Mutex<Child>, mut stderr: impl Read) -> Result<(), String> {
    let mut message = String::new();
    let _ = stderr.read_to_string(&mut message);
    let status = loop {
        let Ok(waited) = child.lock().map(|mut child| child.try_wait()) else {
            return Err("git reader panicked".to_string());
        };
        match waited {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => thread::sleep(WAIT_POLL),
            Err(error) => break Err(error),
        }
    };

    match status {
        Ok(status) if status.success() => Ok(()),
        Ok(status) if message.trim().is_empty() => Err(format!("git exited with {status}")),
        Ok(_) => Err(message.trim_end().to_string()),
        Err(error) => Err(format!("cannot wait for git: {error}")),
    }
}

fn loaded(result: Result<(), String>) -> Loaded {
    match result {
        Ok(()) => Loaded::Done,
        Err(message) => Loaded::Failed(message),
    }
}

fn shown(result: Result<(), String>) -> Shown {
    match result {
        Ok(()) => Shown::Done,
        Err(message) => Shown::Failed(message),
    }
}

#[derive(Debug, Default)]
pub struct Identity {
    pub name: String,
    pub branch: String,
    pub filter: String,
}

fn repo_name(common_dir: &Path) -> String {
    let folder = |path: &Path| path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    if common_dir.file_name().is_some_and(|name| name == ".git") {
        return common_dir.parent().map(folder).unwrap_or_default();
    }

    let name = folder(common_dir);

    name.strip_suffix(".git").map(str::to_string).unwrap_or(name)
}

fn git_command(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("git");
    command
        .current_dir(dir)
        .env("LC_ALL", "C")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "none")
        .args(args);

    command
}

fn git_line(dir: &Path, args: &[&str]) -> Result<String, String> {
    let output = git_command(dir, args)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr);

        return Err(message.trim_end().to_string());
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim_end().to_string())
}

pub fn identity(dir: &Path) -> Result<Identity, String> {
    let common_dir = git_line(dir, &["rev-parse", "--path-format=absolute", "--git-common-dir"])?;
    let branch = match git_line(dir, &["symbolic-ref", "-q", "--short", "HEAD"]) {
        Ok(branch) => branch,
        Err(message) if message.is_empty() => git_line(dir, &["rev-parse", "HEAD"])?.chars().take(SHORT_HASH_WIDTH).collect(),
        Err(message) => return Err(message),
    };

    Ok(Identity {
        name: repo_name(Path::new(&common_dir)),
        branch,
        filter: String::new(),
    })
}

fn spawn_git(dir: &Path, args: &[&str]) -> Result<(Child, ChildStdout, ChildStderr), String> {
    let mut child = git_command(dir, args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("cannot run git: {error}"))?;
    let stdout = child.stdout.take().ok_or("cannot read git output")?;
    let stderr = child.stderr.take().ok_or("cannot read git errors")?;

    Ok((child, stdout, stderr))
}

fn revision_args(revisions: &[String]) -> Vec<&str> {
    if revisions.is_empty() {
        return vec!["--exclude=refs/stash", "--exclude=refs/notes/*", "--all"];
    }

    let mut args = vec!["--end-of-options"];
    args.extend(revisions.iter().map(String::as_str));
    args.push("--");

    args
}

fn log_args(revisions: &[String]) -> Vec<&str> {
    let mut args = vec!["log", "--no-show-signature", "--topo-order", "--decorate=full", LOG_FORMAT];
    args.extend(revision_args(revisions));

    args
}

fn stack_of(head: &str, remote_default: &str) -> Vec<String> {
    vec![head.to_string(), format!("^{remote_default}")]
}

pub fn stack_revisions(dir: &Path, head: &str) -> Result<Vec<String>, String> {
    let remote_default = git_line(dir, &["symbolic-ref", "refs/remotes/origin/HEAD"])?;

    Ok(stack_of(head, &remote_default))
}

pub fn start(dir: &Path, revisions: &[String]) -> Result<Reader, String> {
    let (child, stdout, stderr) = spawn_git(dir, &log_args(revisions))?;
    let child = Arc::new(Mutex::new(child));
    let stopped = Arc::new(AtomicBool::new(false));
    let (sender, events) = channel();

    let thread_child = Arc::clone(&child);
    let thread_stopped = Arc::clone(&stopped);
    thread::spawn(move || {
        let listening = stream_commits(stdout, &sender);
        let last = loaded(finish(&thread_child, stderr));
        if listening && !thread_stopped.load(Ordering::SeqCst) {
            let _ = sender.send(last);
        }
    });

    Ok(Reader { events, child, stopped })
}

pub fn start_show(dir: &Path, hash: &str) -> Result<Reader<Shown>, String> {
    let (child, stdout, stderr) = spawn_git(
        dir,
        &[
            "show",
            "--no-show-signature",
            "--no-textconv",
            "--no-color",
            "--stat",
            "--patch",
            "--format=%b",
            hash,
        ],
    )?;
    let child = Arc::new(Mutex::new(child));
    let stopped = Arc::new(AtomicBool::new(false));
    let (sender, events) = channel();

    let thread_child = Arc::clone(&child);
    let thread_stopped = Arc::clone(&stopped);
    thread::spawn(move || {
        let last = match stream_lines(stdout, &sender) {
            Streamed::Gone => return,
            Streamed::Truncated => {
                if let Ok(mut child) = thread_child.lock() {
                    let _ = child.kill();
                    let _ = child.wait();
                }

                Shown::Done
            }
            Streamed::Complete => shown(finish(&thread_child, stderr)),
        };
        if !thread_stopped.load(Ordering::SeqCst) {
            let _ = sender.send(last);
        }
    });

    Ok(Reader { events, child, stopped })
}
