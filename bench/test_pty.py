"""Drive the real glog binary in a pseudo-terminal and read its screen."""
import functools
import os
import re
import subprocess
import tempfile
import time
import unittest
from pathlib import Path

import screen
import session

PROJECT = Path(__file__).parent.parent
COLUMNS, ROWS = 200, 30
TIMEOUT = 10
ENTER = session.ENTER
HASH = re.compile(r"\b[0-9a-f]{40}\b")
COPY = b"\x1b]52;c;"
ALT_SCREEN_ON, ALT_SCREEN_OFF = b"\x1b[?1049h", b"\x1b[?1049l"
CURSOR_HIDDEN, CURSOR_SHOWN = b"\x1b[?25l", b"\x1b[?25h"
COMMIT_DATE = "2020-01-01T00:00:00+0000"
GIT_ENVIRONMENT = {
    "GIT_CONFIG_GLOBAL": "/dev/null",
    "GIT_CONFIG_NOSYSTEM": "1",
    "GIT_AUTHOR_DATE": COMMIT_DATE,
    "GIT_COMMITTER_DATE": COMMIT_DATE,
}
INHERITED_GIT_VARIABLES = ("GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE")


@functools.cache
def glog_binary():
    """The path in GLOG_BINARY, else the debug binary, built on the first call."""
    binary = os.environ.get("GLOG_BINARY")
    if binary:
        return binary

    subprocess.run(["cargo", "build", "--locked", "--quiet"], cwd=PROJECT, check=True)

    return str(PROJECT / "target" / "debug" / "glog")


def setUpModule():
    glog_binary()


def git(directory, *arguments):
    environment = {name: value for name, value in os.environ.items() if name not in INHERITED_GIT_VARIABLES}
    environment.update(GIT_ENVIRONMENT)
    command = ["git", "-c", "user.name=Ann", "-c", "user.email=ann@example.com", *arguments]
    subprocess.run(command, cwd=directory, env=environment, check=True, stdout=subprocess.DEVNULL)


def make_repository(directory, commits):
    """A repository whose commit N rewrites file.txt with N lines, so each commit after the first has a diff."""
    git(directory, "init", "-q", "-b", "main")
    for number in range(1, commits + 1):
        (Path(directory) / "file.txt").write_text(f"line {number}\n" * number)
        git(directory, "add", "file.txt")
        git(directory, "commit", "-q", "-m", f"commit {number}")


def commit_long_file(directory, lines):
    (Path(directory) / "long.txt").write_text("".join(f"long {number}\n" for number in range(1, lines + 1)))
    git(directory, "add", "long.txt")
    git(directory, "commit", "-q", "-m", "long diff")


class Glog:
    """The glog binary run in a pseudo-terminal on a repository of `commits` commits, plus one adding `long_diff_lines` lines when not 0, killed and reaped when the test ends."""

    def __init__(self, test, commits, long_diff_lines=0):
        directory = tempfile.TemporaryDirectory()
        test.addCleanup(directory.cleanup)
        make_repository(directory.name, commits)
        if long_diff_lines:
            commit_long_file(directory.name, long_diff_lines)

        self.process, self.master = session.start(glog_binary(), directory.name, COLUMNS, ROWS)
        test.addCleanup(self.close)
        self.screen = screen.Screen(COLUMNS, ROWS)
        self.test = test

    def close(self):
        if self.process.poll() is None:
            self.process.kill()

        self.process.wait()
        os.close(self.master)

    def wait_for(self, pattern):
        found = screen.wait_for(self.master, self.screen, lambda current: re.search(pattern, current.text()), TIMEOUT)
        self.test.assertTrue(found, f"no {pattern!r} on the screen:\n{self.screen.text()}")

    def wait_for_bytes(self, sequence):
        found = screen.wait_for(self.master, self.screen, lambda current: sequence in current.raw, TIMEOUT)
        self.test.assertTrue(found, f"no {sequence!r} in the output")

    def press(self, key):
        os.write(self.master, key)

    def press_until(self, key, pattern):
        """Press `key` again and again until `pattern` is on the screen, for a key whose effect depends on what has arrived."""
        deadline = time.monotonic() + TIMEOUT
        while not screen.wait_for(self.master, self.screen, lambda current: re.search(pattern, current.text()), 0.1):
            self.test.assertLess(time.monotonic(), deadline, f"no {pattern!r} on the screen:\n{self.screen.text()}")
            self.press(key)

    def quit(self):
        """Press `q`; the exit code, with all the output read."""
        self.press(b"q")
        screen.read_all(self.master, self.screen, TIMEOUT)

        return self.process.wait(TIMEOUT)


class Keyboard(unittest.TestCase):
    def test_j_moves_the_position_enter_shows_the_hash_and_a_diff_y_copies_and_q_quits(self):
        glog = Glog(self, 3)
        glog.wait_for("1/3")
        glog.wait_for(r"\b\d+y\b")

        glog.press(b"j")
        glog.wait_for("2/3")

        glog.press(ENTER)
        glog.wait_for(HASH.pattern)
        glog.wait_for(r"\+line 2")

        glog.press(b"y")
        glog.wait_for_bytes(COPY)

        self.assertEqual(glog.quit(), 0)

    def test_a_diff_longer_than_the_first_batch_scrolls_to_its_last_line(self):
        glog = Glog(self, 1, long_diff_lines=1000)
        glog.wait_for("1/2")

        glog.press(ENTER)
        glog.wait_for(r"\+long 1\b")
        glog.press_until(b"G", r"\+long 1000\b")

        self.assertEqual(glog.quit(), 0)

    def test_the_terminal_is_restored_after_a_normal_exit(self):
        glog = Glog(self, 2)
        glog.wait_for("1/2")

        glog.quit()

        raw = glog.screen.raw
        self.assertGreater(raw.rfind(ALT_SCREEN_OFF), raw.rfind(ALT_SCREEN_ON))
        self.assertGreater(raw.rfind(CURSOR_SHOWN), raw.rfind(CURSOR_HIDDEN))

    def test_a_repository_with_one_commit_shows_1_of_1_and_quits_with_code_0(self):
        glog = Glog(self, 1)
        glog.wait_for("1/1")

        self.assertEqual(glog.quit(), 0)


if __name__ == "__main__":
    unittest.main()
