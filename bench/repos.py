"""Create the synthetic repositories the bench measures."""
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path("/tmp/glog-bench")
GENERATOR = Path(__file__).with_name("gen.py")
SIZES = {
    "smoke": (300, 10),
    "s": (10_000, 100),
    "m": (100_000, 1_000),
    "l": (1_000_000, 5_000),
}
MODE_CHANGES = 5_000


def init(path):
    subprocess.run(["git", "init", "--quiet", "--bare", "--initial-branch=main", path], check=True)


def generate(path, commits, branches):
    init(path)
    stream = subprocess.Popen([sys.executable, GENERATOR, str(commits), str(branches)], stdout=subprocess.PIPE)
    subprocess.run(["git", "fast-import", "--quiet"], cwd=path, stdin=stream.stdout, check=True)
    if stream.wait() != 0:
        raise subprocess.CalledProcessError(stream.returncode, stream.args)

    subprocess.run(["git", "commit-graph", "write", "--reachable"], cwd=path, check=True, stderr=subprocess.DEVNULL)


def mode_commit(clock, mode):
    """The fast-import text of a commit that writes the same files as any other, with this mode."""
    files = [
        f"M {mode} inline src/module{index % 100:03}/component_{index:06}.sh\ndata 2\nx\n\n"
        for index in range(MODE_CHANGES)
    ]

    return f"commit refs/heads/main\ncommitter Ada <a@example.com> {clock} +0000\ndata 5\nmodes\n" + "".join(files)


def generate_modes(path):
    init(path)
    stream = mode_commit(1_500_000_000, "100644") + mode_commit(1_500_000_060, "100755")
    subprocess.run(["git", "fast-import", "--quiet"], cwd=path, input=stream.encode(), check=True)


def remove_folder(path):
    if path.exists():
        shutil.rmtree(path)


def ensure_built(name, build):
    """The repository of this name, made by `build` in a partial folder first when it is missing or incomplete."""
    path = ROOT / f"repo-{name}"
    if (path / "HEAD").is_file() and (path / "config").is_file():
        return path

    remove_folder(path)
    partial = ROOT / f"repo-{name}.partial"
    remove_folder(partial)
    build(partial)
    partial.rename(path)

    return path


def ensure(size):
    return ensure_built(size, lambda path: generate(path, *SIZES[size]))


def ensure_modes():
    """A repository whose last commit changes the mode of `MODE_CHANGES` files."""
    return ensure_built("modes", generate_modes)
