use std::{
    io::{self, IsTerminal, Write},
    path::Path,
    process::ExitCode,
    sync::mpsc::{RecvTimeoutError, TryRecvError},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use clap::Parser;
use glog::{
    clipboard::osc52,
    draw::render,
    history::History,
    nav::{Effect, Loading, Session, Step, advance, complete_search, draws_without_key, fit_session, receive_show, tick},
    panel::Shown,
    read::{Loaded, Reader, identity, stack_revisions, start, start_show},
    status::StatusContext,
};
use ratatui::{
    DefaultTerminal,
    crossterm::event::{self, Event},
    layout::Size,
};

const SLOW_START: Duration = Duration::from_millis(500);
const POLL: Duration = Duration::from_millis(50);
const SLIDE_FRAME: Duration = Duration::from_millis(16);

fn clock_seconds() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(elapsed) => i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX),
        Err(error) => {
            eprintln!("cannot read the clock: {error}");

            0
        }
    }
}

fn drain(reader: &Reader, history: &mut History, loading: Loading) -> Loading {
    let mut loading = loading;

    while matches!(loading, Loading::Reading) {
        match reader.events.try_recv() {
            Ok(Loaded::Commits(commits)) => commits.into_iter().for_each(|commit| history.push(commit)),
            Ok(Loaded::Done) => loading = Loading::Done,
            Ok(Loaded::Failed(message)) => loading = Loading::Failed(message),
            Err(TryRecvError::Empty) => break,
            Err(TryRecvError::Disconnected) => loading = Loading::Failed("git stopped unexpectedly".to_string()),
        }
    }

    loading
}

fn drain_show(show: Option<Reader<Shown>>, session: Session) -> (Session, Option<Reader<Shown>>) {
    let mut show = show;
    let mut session = session;

    while let Some(reader) = &show {
        let event = match reader.events.try_recv() {
            Ok(event) => event,
            Err(TryRecvError::Empty) => break,
            Err(TryRecvError::Disconnected) => Shown::Failed("git stopped unexpectedly".to_string()),
        };

        if !matches!(event, Shown::Lines(_) | Shown::Truncated(_)) {
            show = None;
        }

        session = receive_show(session, event);
    }

    (session, show)
}

fn stop_show(show: Option<Reader<Shown>>) {
    if let Some(reader) = show {
        reader.stop();
    }
}

fn poll_wait(sliding: bool) -> Duration {
    if sliding {
        return SLIDE_FRAME;
    }

    POLL
}

fn key_pressed(loading: &Loading, reading_show: bool, sliding: bool) -> io::Result<Option<event::KeyEvent>> {
    if draws_without_key(loading, reading_show, sliding) && !event::poll(poll_wait(sliding))? {
        return Ok(None);
    }

    match event::read()? {
        Event::Key(key) => Ok(Some(key)),
        _ => Ok(None),
    }
}

fn open_show(hash: &str, show: Option<Reader<Shown>>, session: Session) -> (Session, Option<Reader<Shown>>) {
    stop_show(show);

    match start_show(Path::new("."), hash) {
        Ok(reader) => (session, Some(reader)),
        Err(message) => (receive_show(session, Shown::Failed(message)), None),
    }
}

fn run_effects(
    terminal: &mut DefaultTerminal,
    effects: Vec<Effect>,
    show: Option<Reader<Shown>>,
    session: Session,
) -> io::Result<(Session, Option<Reader<Shown>>)> {
    let mut show = show;
    let mut session = session;

    for effect in effects {
        match effect {
            Effect::Copy(text) => terminal.backend_mut().write_all(osc52(&text).as_bytes())?,
            Effect::Show(hash) => (session, show) = open_show(&hash, show, session),
            Effect::StopShow => stop_show(show.take()),
        }
    }

    terminal.backend_mut().flush()?;

    Ok((session, show))
}

fn draw_frame(
    terminal: &mut DefaultTerminal,
    history: &History,
    session: Session,
    loading: &Loading,
    context: &StatusContext,
    now: i64,
) -> io::Result<(Session, Size)> {
    let size = terminal.size()?;
    let session = fit_session(session, history, usize::from(size.width), usize::from(size.height));
    terminal.draw(|frame| render(frame, history, &session, loading, context, now))?;

    Ok((session, size))
}

fn event_loop(terminal: &mut DefaultTerminal, reader: &Reader, history: &mut History, context: &StatusContext, now: i64) -> io::Result<()> {
    let mut session = Session::default();
    let mut loading = Loading::Reading;
    let mut show = None;
    let mut last_frame = Instant::now();

    loop {
        session = tick(session, last_frame.elapsed());
        last_frame = Instant::now();
        loading = drain(reader, history, loading);
        (session, show) = drain_show(show, session);
        session = complete_search(session, history);

        let (drawn, size) = draw_frame(terminal, history, session, &loading, context, now)?;
        session = drawn;

        let Some(key) = key_pressed(&loading, show.is_some(), session.slide.is_some())? else {
            continue;
        };

        session = tick(session, last_frame.elapsed());
        match advance(session, key, history, usize::from(size.width), usize::from(size.height)) {
            Step::Continue(next, effects) => {
                (session, show) = run_effects(terminal, effects, show, next)?;
                last_frame = Instant::now();
            }
            Step::Quit => {
                stop_show(show);

                return Ok(());
            }
        }
    }
}

fn stopped() -> Loaded {
    Loaded::Failed("git stopped unexpectedly".to_string())
}

fn receive_first(reader: &Reader, waiting: bool) -> Loaded {
    let early = reader.events.recv_timeout(SLOW_START);
    if !matches!(early, Err(RecvTimeoutError::Timeout)) {
        return early.unwrap_or_else(|_| stopped());
    }

    if waiting {
        eprint!("glog: reading history…");
        let _ = io::stderr().flush();
    }

    reader.events.recv().unwrap_or_else(|_| stopped())
}

fn first_event(reader: &Reader) -> Loaded {
    let waiting = io::stderr().is_terminal();
    let event = receive_first(reader, waiting);

    if waiting {
        eprint!("\r\x1b[2K");
    }

    event
}

#[derive(Parser)]
#[command(
    version,
    about = "A coloured git log graph for the terminal that never changes the repository",
    after_help = "Keys:\n  j       Move the selection down, or scroll the diff down with the panel open\n  k       Move the selection up, or scroll the diff up with the panel open\n  h       Scroll the graph left, or the diff left with the panel open\n  l       Scroll the graph right, or the diff right with the panel open\n  g       Select the first commit, or scroll to the top of the diff\n  G       Select the last loaded commit, or scroll to the bottom of the diff\n  Ctrl+d  Move the selection down half a page, or scroll the diff down half a page\n  Ctrl+u  Move the selection up half a page, or scroll the diff up half a page\n  /       Search for a commit\n  n       Select the next match\n  N       Select the previous match\n  Enter   Open the detail panel on the selected commit, or close it\n  J       Move the selection down with the panel open\n  K       Move the selection up with the panel open\n  y       Copy the hash of the selected commit\n  Esc     Close the input or the panel, or clear the search\n  q       Quit\n  Ctrl+C  Quit"
)]
struct Cli {
    /// Show only the commits these git revisions keep, like `feature ^main` or `main..feature`
    #[arg(conflicts_with = "stack")]
    revisions: Vec<String>,

    /// Show the commits of a branch that its remote default branch does not have, like `--stack feature`, or of HEAD with no value
    #[arg(long, value_name = "HEAD", num_args = 0..=1)]
    stack: Option<Option<String>>,
}

fn empty_filter_message(filter: &str) -> String {
    if filter.is_empty() {
        return "glog: no commits yet".to_string();
    }

    format!("glog: no commits match {filter}")
}

fn launch_revisions(cli: &Cli) -> Result<Vec<String>, String> {
    match &cli.stack {
        Some(head) => stack_revisions(Path::new("."), head.as_deref().unwrap_or("HEAD")),
        None => Ok(cli.revisions.clone()),
    }
}

fn filter_text(cli: &Cli, branch: &str) -> String {
    match &cli.stack {
        Some(head) => format!("stack {}", head.as_deref().unwrap_or(branch)),
        None => cli.revisions.join(" "),
    }
}

fn status_context(cli: &Cli) -> Result<StatusContext, String> {
    let identity = identity(Path::new("."))?;

    Ok(StatusContext {
        filter: filter_text(cli, &identity.branch),
        identity,
    })
}

fn first_history(reader: &Reader, filter: &str) -> Result<History, String> {
    let mut history = History::default();

    match first_event(reader) {
        Loaded::Commits(commits) => commits.into_iter().for_each(|commit| history.push(commit)),
        Loaded::Done => return Err(empty_filter_message(filter)),
        Loaded::Failed(message) => return Err(message),
    }

    Ok(history)
}

fn run_terminal(reader: &Reader, history: &mut History, context: &StatusContext) -> Result<(), String> {
    let now = clock_seconds();
    let mut terminal = ratatui::try_init().map_err(|error| error.to_string())?;
    let result = event_loop(&mut terminal, reader, history, context, now);
    ratatui::restore();

    result.map_err(|error| error.to_string())
}

fn show_history(cli: &Cli, reader: &Reader) -> Result<(), String> {
    let context = status_context(cli)?;
    let mut history = first_history(reader, &context.filter)?;

    run_terminal(reader, &mut history, &context)
}

fn run(cli: &Cli) -> Result<(), String> {
    let reader = start(Path::new("."), &launch_revisions(cli)?)?;
    let result = show_history(cli, &reader);
    reader.stop();

    result
}

fn main() -> ExitCode {
    let Err(message) = run(&Cli::parse()) else {
        return ExitCode::SUCCESS;
    };
    eprintln!("{message}");

    ExitCode::FAILURE
}
