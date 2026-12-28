"""Measure the release glog binary in a pseudo-terminal on synthetic repositories."""
import argparse
import subprocess
import sys
import time
from dataclasses import dataclass, field, replace
from pathlib import Path

import budget
import panel
import report
import repos
import search
import session

PROJECT = Path(__file__).parent.parent
BINARY = PROJECT / "target" / "release" / "glog"
COLUMNS, ROWS = 200, 50
KEYS = 200
START_TIMEOUT = 60


@dataclass
class Measure:
    first_frame_ms: float
    loaded_ms: float
    latencies_ms: list[float]
    timed_out: bool
    memory_mb: float
    searches: list[tuple[str, float | None]]
    panel: list[tuple[str, float | None]]
    loading: list[tuple[str, float | None]] = field(default_factory=list)


def key_after_jump(master, end):
    """Press G when `end` asks for it: the key to time from there, or None when G got no frame."""
    if not end:
        return b"j"

    if session.key_latency(master, b"G", budget.KEY_TIMEOUT) is None:
        return None

    return b"k"


def press_keys(master, key):
    latencies_ms = []
    for _ in range(KEYS):
        latency = session.key_latency(master, key, budget.KEY_TIMEOUT)
        if latency is None:
            return latencies_ms, True

        latencies_ms.append(latency * 1000)

    return latencies_ms, False


def time_moves(master, end):
    """The latencies of the moves and whether a key got no frame, `G` included."""
    key = key_after_jump(master, end)
    if key is None:
        return [], True

    return press_keys(master, key)


def wait_first_frame(master):
    if not session.wait_frame(master, START_TIMEOUT):
        sys.exit(f"glog drew no frame within {START_TIMEOUT} s")


def wait_loaded(process, master, start):
    while session.has_git_child(process):
        if time.monotonic() - start > START_TIMEOUT:
            sys.exit(f"glog was still loading after {START_TIMEOUT} s")

        session.drain(master, 0.01)


def play_scenarios(master):
    """Time the searches, then the panel unless a search key got no frame."""
    search_keys = [key for query in search.QUERIES for key in search.script(query)]
    searches = session.play(master, search_keys, budget.KEY_TIMEOUT)
    if any(ms is None for _, ms in searches):
        return searches, []

    return searches, session.play(master, panel.script(), budget.KEY_TIMEOUT)


def measure(repo, end):
    start = time.monotonic()
    process, master = session.start(BINARY, repo, COLUMNS, ROWS)
    try:
        wait_first_frame(master)
        first_frame_ms = (time.monotonic() - start) * 1000
        wait_loaded(process, master, start)
        loaded_ms = (time.monotonic() - start) * 1000
        session.drain(master, 0.3)
        latencies_ms, timed_out = time_moves(master, end)

        searches = []
        panel_timings = []
        if not end and not timed_out:
            searches, panel_timings = play_scenarios(master)

        memory_mb = session.memory(process)
    finally:
        session.stop(process, master)

    return Measure(first_frame_ms, loaded_ms, latencies_ms, timed_out, memory_mb, searches, panel_timings)


def time_loading_panel(repo):
    """Time the keys pressed while the panel loads the last commit of `repo`, in a session of its own."""
    start = time.monotonic()
    process, master = session.start(BINARY, repo, COLUMNS, ROWS)
    try:
        wait_first_frame(master)
        wait_loaded(process, master, start)
        session.drain(master, 0.3)

        return session.play(master, panel.loading_script(), budget.KEY_TIMEOUT, panel.LOADING_PAUSE)
    finally:
        session.stop(process, master)


def arguments():
    parser = argparse.ArgumentParser(description=__doc__)
    size = parser.add_mutually_exclusive_group(required=True)
    size.add_argument("size", nargs="?", choices=["s", "m", "l"], help="the repository to measure")
    size.add_argument("--smoke", action="store_true", help="measure a tiny repository")
    parser.add_argument("--check", action="store_true", help="fail when a budget of the scale spec is exceeded")
    parser.add_argument("--end", action="store_true", help="press G first and measure k from the last commit")

    return parser.parse_args()


def main():
    args = arguments()
    size = args.size
    if args.smoke:
        size = "smoke"

    repo = repos.ensure(size)
    subprocess.run(["cargo", "build", "--release", "--locked", "--quiet"], cwd=PROJECT, check=True)
    # cargo links the binary anew on every build, and macOS takes 200 ms to check a new file on its first run.
    subprocess.run([BINARY, "--version"], check=True, stdout=subprocess.DEVNULL)
    result = measure(repo, args.end)
    if not args.end:
        result = replace(result, loading=time_loading_panel(repos.ensure_modes()))

    print("\n".join(report.report(result)))

    failures = budget.failures_of(result, args.check)
    if failures:
        sys.exit("\n".join(failures))


if __name__ == "__main__":
    main()
