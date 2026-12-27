use std::{
    io::{self, BufRead, BufReader, Read},
    path::Path,
    process::{Child, ChildStdout, Command, ExitStatus, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use crate::{
    history::{Identity, SHORT_HASH_WIDTH},
    panel::Shown,
    parse::{Commit, parse_commit},
    visible::reveal,
};

const LOG_FORMAT: &str = "--format=%H%x1f%P%x1f%D%x1f%at%x1f%an%x1f%s";
const FIRST_BATCH: usize = 256;
const BATCH: usize = 4096;
const MAX_DIFF_LINES: usize = 10_000;
const TRUNCATED: &str = "diff truncated at 10,000 lines";
const MAX_LINE_BYTES: u64 = 64 * 1024;
const MAX_STDERR_BYTES: u64 = 64 * 1024;
const LINE_CUT: &str = "… [line truncated]";
const WAIT_POLL: Duration = Duration::from_millis(5);

pub enum Loaded {
    Commits(Vec<Commit>),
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

enum Streamed {
    Complete,
    Truncated,
    Gone,
    Failed(String),
}

fn discard_line(reader: &mut impl BufRead) -> io::Result<bool> {
    let mut discarded = false;
    loop {
        let buffer = reader.fill_buf()?;
        if buffer.is_empty() {
            return Ok(discarded);
        }

        let Some(end) = buffer.iter().position(|&byte| byte == b'\n') else {
            discarded = true;
            let length = buffer.len();
            reader.consume(length);

            continue;
        };
        discarded |= end > 0;
        reader.consume(end + 1);

        return Ok(discarded);
    }
}

fn next_line(reader: &mut impl BufRead) -> io::Result<Option<String>> {
    let mut line = Vec::new();
    if reader.by_ref().take(MAX_LINE_BYTES).read_until(b'\n', &mut line)? == 0 {
        return Ok(None);
    }

    let mut text = String::from_utf8_lossy(&line).trim_end_matches('\n').to_string();
    if line.last() != Some(&b'\n') && discard_line(reader)? {
        text.push_str(LINE_CUT);
    }

    Ok(Some(text))
}

fn stream_batches<T>(stdout: impl Read, limit: usize, parse: impl Fn(String) -> Option<T>, send: impl Fn(Vec<T>) -> bool) -> Streamed {
    let mut lines = BufReader::new(stdout);
    let mut batch = Vec::new();
    let mut sent = 0;

    loop {
        let line = match next_line(&mut lines) {
            Ok(Some(line)) => line,
            Ok(None) => break,
            Err(error) => return Streamed::Failed(format!("cannot read git output: {error}")),
        };
        if sent + batch.len() == limit {
            if !batch.is_empty() && !send(batch) {
                return Streamed::Gone;
            }

            return Streamed::Truncated;
        }
        batch.extend(parse(line));
        if batch.len() >= batch_size(sent) {
            sent += batch.len();
            if !send(std::mem::take(&mut batch)) {
                return Streamed::Gone;
            }
        }
    }

    if batch.is_empty() || send(batch) {
        return Streamed::Complete;
    }

    Streamed::Gone
}

fn stream_commits(stdout: impl Read, events: &Sender<Loaded>) -> Streamed {
    stream_batches(
        stdout,
        usize::MAX,
        |line| parse_commit(&line),
        |commits| events.send(Loaded::Commits(commits)).is_ok(),
    )
}

fn stream_lines(stdout: impl Read, events: &Sender<Shown>) -> Streamed {
    let send = |lines: Vec<String>| events.send(Shown::Lines(lines)).is_ok();

    match stream_batches(stdout, MAX_DIFF_LINES, Some, send) {
        Streamed::Truncated if events.send(Shown::Truncated(TRUNCATED.to_string())).is_err() => Streamed::Gone,
        streamed => streamed,
    }
}

fn reap(child: &Mutex<Child>) {
    if let Ok(mut child) = child.lock() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn last_event<E>(streamed: Streamed, child: &Mutex<Child>, stderr: JoinHandle<io::Result<String>>, done: fn(Result<(), String>) -> E) -> Option<E> {
    match streamed {
        Streamed::Gone => {
            let _ = finish(child, stderr);

            None
        }
        Streamed::Truncated => {
            reap(child);

            Some(done(Ok(())))
        }
        Streamed::Failed(message) => {
            reap(child);

            Some(done(Err(message)))
        }
        Streamed::Complete => Some(done(finish(child, stderr))),
    }
}

fn spawn_reader<E: Send + 'static>(
    (child, stdout, stderr): (Child, ChildStdout, JoinHandle<io::Result<String>>),
    stream: impl FnOnce(ChildStdout, &Sender<E>) -> Streamed + Send + 'static,
    done: fn(Result<(), String>) -> E,
) -> Reader<E> {
    let child = Arc::new(Mutex::new(child));
    let stopped = Arc::new(AtomicBool::new(false));
    let (sender, events) = channel();

    let thread_child = Arc::clone(&child);
    let thread_stopped = Arc::clone(&stopped);
    thread::spawn(move || {
        let streamed = stream(stdout, &sender);
        let Some(last) = last_event(streamed, &thread_child, stderr, done) else {
            return;
        };

        if !thread_stopped.load(Ordering::SeqCst) {
            let _ = sender.send(last);
        }
    });

    Reader { events, child, stopped }
}

fn drain_stderr(mut stderr: impl Read + Send + 'static) -> JoinHandle<io::Result<String>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        (&mut stderr).take(MAX_STDERR_BYTES).read_to_end(&mut bytes)?;
        io::copy(&mut stderr, &mut io::sink())?;

        Ok(String::from_utf8_lossy(&bytes).into_owned())
    })
}

fn error_output(child: &Mutex<Child>, stderr: JoinHandle<io::Result<String>>) -> Result<String, String> {
    match stderr.join() {
        Ok(Ok(message)) => Ok(message),
        Ok(Err(error)) => {
            reap(child);

            Err(format!("cannot read git errors: {error}"))
        }
        Err(_) => {
            reap(child);

            Err("git reader panicked".to_string())
        }
    }
}

fn wait_for(child: &Mutex<Child>) -> Result<ExitStatus, String> {
    loop {
        let Ok(waited) = child.lock().map(|mut child| child.try_wait()) else {
            return Err("git reader panicked".to_string());
        };
        match waited {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => thread::sleep(WAIT_POLL),
            Err(error) => return Err(format!("cannot wait for git: {error}")),
        }
    }
}

fn outcome(status: ExitStatus, message: &str) -> Result<(), String> {
    if status.success() {
        return Ok(());
    }

    if message.trim().is_empty() {
        return Err(format!("git exited with {status}"));
    }

    Err(message.trim_end().to_string())
}

fn finish(child: &Mutex<Child>, stderr: JoinHandle<io::Result<String>>) -> Result<(), String> {
    let message = error_output(child, stderr)?;
    let status = wait_for(child)?;

    outcome(status, &message)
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
        branch: reveal(&branch),
    })
}

fn spawn_git(dir: &Path, args: &[&str]) -> Result<(Child, ChildStdout, JoinHandle<io::Result<String>>), String> {
    let mut child = git_command(dir, args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("cannot run git: {error}"))?;
    let stdout = child.stdout.take().ok_or("cannot read git output")?;
    let stderr = child.stderr.take().ok_or("cannot read git errors")?;

    Ok((child, stdout, drain_stderr(stderr)))
}

fn revision_args(revisions: &[String]) -> Vec<&str> {
    if revisions.is_empty() {
        return vec!["--ignore-missing", "HEAD", "--branches", "--remotes", "--tags", "--"];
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
    let spawned = spawn_git(dir, &log_args(revisions))?;

    Ok(spawn_reader(spawned, stream_commits, loaded))
}

pub fn start_show(dir: &Path, hash: &str) -> Result<Reader<Shown>, String> {
    let spawned = spawn_git(
        dir,
        &[
            "-c",
            "core.quotePath=false",
            "show",
            "--no-show-signature",
            "--no-textconv",
            "--no-color",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--numstat",
            "--patch",
            "--format=%b%x00",
            hash,
        ],
    )?;

    Ok(spawn_reader(spawned, stream_lines, shown))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FailsAfterLine {
        sent: bool,
    }

    impl Read for FailsAfterLine {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if self.sent {
                return Err(io::Error::other("boom"));
            }

            self.sent = true;
            buffer[..2].copy_from_slice(b"a\n");

            Ok(2)
        }
    }

    struct FailsAtOnce;

    impl Read for FailsAtOnce {
        fn read(&mut self, _buffer: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("boom"))
        }
    }

    fn finished_child() -> Mutex<Child> {
        let mut child = Command::new("git")
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        child.wait().unwrap();

        Mutex::new(child)
    }

    #[test]
    fn a_git_failing_without_a_word_is_reported_by_its_status() {
        let status = std::os::unix::process::ExitStatusExt::from_raw(9);

        let result = outcome(status, "");

        assert!(matches!(result, Err(message) if message.starts_with("git exited with")));
    }

    #[test]
    fn a_stdout_read_error_ends_as_a_failed_event() {
        let (sender, _events) = channel();
        let streamed = stream_commits(FailsAfterLine { sent: false }, &sender);

        let last = last_event(streamed, &finished_child(), drain_stderr(io::empty()), loaded);

        assert!(matches!(last, Some(Loaded::Failed(message)) if message == "cannot read git output: boom"));
    }

    #[test]
    fn a_stdout_read_error_ends_a_diff_as_a_failed_event() {
        let (sender, _events) = channel();
        let streamed = stream_lines(FailsAfterLine { sent: false }, &sender);

        let last = last_event(streamed, &finished_child(), drain_stderr(io::empty()), shown);

        assert!(matches!(last, Some(Shown::Failed(message)) if message == "cannot read git output: boom"));
    }

    #[test]
    fn a_stderr_read_error_is_reported() {
        let result = finish(&finished_child(), drain_stderr(FailsAtOnce));

        assert_eq!(result, Err("cannot read git errors: boom".to_string()));
    }

    #[test]
    fn a_stderr_of_a_megabyte_is_read_to_its_end_and_only_64_kb_are_kept() {
        let stderr = io::repeat(b'e').take(1024 * 1024);

        let message = drain_stderr(stderr).join().unwrap().unwrap();

        assert_eq!(message.len(), 64 * 1024);
    }
}
