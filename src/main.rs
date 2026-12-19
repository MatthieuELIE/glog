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
    draw::{max_offset, panel_columns, panel_diff_rows, render},
    history::History,
    nav::{Effect, Loading, Session, Step, advance, complete_search, draws_without_key, fit, list_height, receive_show, tick},
    panel::fit_panel,
    read::{Identity, Loaded, Reader, Shown, identity, stack_revisions, start, start_show},
};
use ratatui::{
    DefaultTerminal,
    crossterm::event::{self, Event},
};

const SLOW_START: Duration = Duration::from_millis(500);
const POLL: Duration = Duration::from_millis(50);
const SLIDE_FRAME: Duration = Duration::from_millis(16);

fn clock_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX))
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

fn drain_show(show: &mut Option<Reader<Shown>>, session: Session) -> Session {
    let mut session = session;

    while let Some(reader) = show {
        match reader.events.try_recv() {
            Ok(Shown::Lines(lines)) => session = receive_show(session, Shown::Lines(lines)),
            Ok(last) => {
                session = receive_show(session, last);
                *show = None;
            }
            Err(TryRecvError::Empty) => break,
            Err(TryRecvError::Disconnected) => {
                session = receive_show(session, Shown::Failed("git stopped unexpectedly".to_string()));
                *show = None;
            }
        }
    }

    session
}

fn stop_show(show: &mut Option<Reader<Shown>>) {
    if let Some(reader) = show.take() {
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

fn run_effects(terminal: &mut DefaultTerminal, effects: Vec<Effect>, show: &mut Option<Reader<Shown>>, session: Session) -> io::Result<Session> {
    let mut session = session;

    for effect in effects {
        match effect {
            Effect::Copy(text) => terminal.backend_mut().write_all(osc52(&text).as_bytes())?,
            Effect::Show(hash) => {
                stop_show(show);
                match start_show(Path::new("."), &hash) {
                    Ok(reader) => *show = Some(reader),
                    Err(message) => session = receive_show(session, Shown::Failed(message)),
                }
            }
            Effect::StopShow => stop_show(show),
        }
    }
    terminal.backend_mut().flush()?;

    Ok(session)
}

fn event_loop(terminal: &mut DefaultTerminal, reader: &Reader, history: &mut History, identity: &Identity, now: i64) -> io::Result<()> {
    let mut session = Session::default();
    let mut loading = Loading::Reading;
    let mut show = None;
    let mut last_frame = Instant::now();

    loop {
        session = tick(session, last_frame.elapsed());
        last_frame = Instant::now();
        loading = drain(reader, history, loading);
        session = drain_show(&mut show, session);
        session = complete_search(std::mem::take(&mut session), history);
        let size = terminal.size()?;
        session.view = fit(
            session.view,
            history.len(),
            list_height(usize::from(size.height)),
            max_offset(history.max_lanes(), usize::from(size.width)),
        );
        session.panel = session.panel.map(|panel| {
            Box::new(fit_panel(
                *panel,
                panel_diff_rows(usize::from(size.height)),
                panel_columns(usize::from(size.width)),
            ))
        });
        terminal.draw(|frame| render(frame, history, &session, &loading, identity, now))?;

        if let Some(key) = key_pressed(&loading, show.is_some(), session.slide.is_some())? {
            session = tick(session, last_frame.elapsed());
            match advance(
                std::mem::take(&mut session),
                key,
                history,
                usize::from(size.width),
                usize::from(size.height),
            ) {
                Step::Continue(next, effects) => {
                    session = run_effects(terminal, effects, &mut show, next)?;
                    last_frame = Instant::now();
                }
                Step::Quit => {
                    stop_show(&mut show);

                    return Ok(());
                }
            }
        }
    }
}

fn first_event(reader: &Reader) -> Loaded {
    let waiting = io::stderr().is_terminal();
    let event = match reader.events.recv_timeout(SLOW_START) {
        Ok(event) => Ok(event),
        Err(RecvTimeoutError::Timeout) => {
            if waiting {
                eprint!("glog: reading history…");
                let _ = io::stderr().flush();
            }
            reader.events.recv()
        }
        Err(RecvTimeoutError::Disconnected) => Err(std::sync::mpsc::RecvError),
    };
    if waiting {
        eprint!("\r\x1b[2K");
    }

    event.unwrap_or_else(|_| Loaded::Failed("git stopped unexpectedly".to_string()))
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

fn main() -> ExitCode {
    let cli = Cli::parse();

    let revisions = match launch_revisions(&cli) {
        Ok(revisions) => revisions,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };

    let reader = match start(Path::new("."), &revisions) {
        Ok(reader) => reader,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };

    let identity = match identity(Path::new(".")) {
        Ok(identity) => Identity {
            filter: filter_text(&cli, &identity.branch),
            ..identity
        },
        Err(message) => {
            reader.stop();
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };

    let mut history = History::default();
    match first_event(&reader) {
        Loaded::Commits(commits) => commits.into_iter().for_each(|commit| history.push(commit)),
        Loaded::Done => {
            eprintln!("{}", empty_filter_message(&identity.filter));
            return ExitCode::FAILURE;
        }
        Loaded::Failed(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    }

    let now = clock_seconds();
    let result = ratatui::run(|terminal| event_loop(terminal, &reader, &mut history, &identity, now));
    reader.stop();

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
