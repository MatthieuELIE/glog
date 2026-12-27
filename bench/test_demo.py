import hashlib
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

DEMO = Path(__file__).with_name("demo")
REFS_DIGEST_OF_SCRIPT = {
    "make-demo.sh": "20f3944b0387b827960a096a2df7b0454f90778e09d69c005e2a54cd467ca44b",
    "make-real.sh": "f283b72ef0e8c11f7a7ca45b8bd81e3dafe23882d480c68b3b87448bea8df2b8",
    "make-wide.sh": "6debaf7d4b106942b3da65a889a2fd48d645847d49635d163f3677fb10802a8f",
}


def build(script, output, **options):
    return subprocess.run([DEMO / script, output], capture_output=True, text=True, **options)


def refs_digest_of(repository):
    """Digest of HEAD, attached or detached, and of every ref with its target."""
    command = ["git", "for-each-ref", "--format=%(objectname) %(refname) %(symref)"]
    head = (repository / ".git" / "HEAD").read_text()
    refs = subprocess.run(command, cwd=repository, capture_output=True, text=True, check=True).stdout

    return hashlib.sha256((head + refs).encode()).hexdigest()


class DemoScripts(unittest.TestCase):
    def setUp(self):
        root = tempfile.TemporaryDirectory()
        self.addCleanup(root.cleanup)
        self.root = Path(root.name)

    def test_a_script_builds_the_same_history_whether_its_folder_exists_or_not(self):
        for script, digest in REFS_DIGEST_OF_SCRIPT.items():
            output = self.root / script

            for run in ("folder absent", "folder present"):
                with self.subTest(script=script, run=run):
                    built = build(script, output)

                    self.assertEqual((built.returncode, built.stderr), (0, ""))
                    self.assertEqual(refs_digest_of(output), digest)

    def test_a_script_builds_inside_an_empty_folder_without_deleting_it(self):
        for script, digest in REFS_DIGEST_OF_SCRIPT.items():
            with self.subTest(script=script):
                output = self.root / script
                output.mkdir()
                inode = output.stat().st_ino

                built = build(script, output)

                self.assertEqual((built.returncode, built.stderr), (0, ""))
                self.assertEqual(refs_digest_of(output), digest)
                self.assertEqual(output.stat().st_ino, inode)

    def test_a_script_builds_a_relative_folder_in_the_current_one_despite_cdpath(self):
        elsewhere = self.root / "elsewhere"

        for script, digest in REFS_DIGEST_OF_SCRIPT.items():
            with self.subTest(script=script):
                (elsewhere / script).mkdir(parents=True)

                built = build(script, script, cwd=self.root, env={**os.environ, "CDPATH": str(elsewhere)})

                self.assertEqual((built.returncode, built.stderr), (0, ""))
                self.assertEqual(refs_digest_of(self.root / script), digest)

    def test_a_script_ignores_the_identity_and_the_ignore_file_of_the_user(self):
        (self.root / "git").mkdir()
        (self.root / "git" / "ignore").write_text("*.txt\n")
        identity = {
            "GIT_AUTHOR_NAME": "Mallory",
            "GIT_AUTHOR_EMAIL": "mallory@example.com",
            "GIT_COMMITTER_NAME": "Mallory",
            "GIT_COMMITTER_EMAIL": "mallory@example.com",
        }
        environment = {**os.environ, **identity, "XDG_CONFIG_HOME": str(self.root)}

        for script, digest in REFS_DIGEST_OF_SCRIPT.items():
            with self.subTest(script=script):
                output = self.root / script

                built = build(script, output, env=environment)

                self.assertEqual((built.returncode, built.stderr), (0, ""))
                self.assertEqual(refs_digest_of(output), digest)

    def test_a_script_leaves_a_folder_it_did_not_create_untouched_and_says_so(self):
        for script in REFS_DIGEST_OF_SCRIPT:
            with self.subTest(script=script):
                output = self.root / script
                subprocess.run(["git", "init", "-q", output], check=True)
                (output / "work.txt").write_text("mine")

                refused = build(script, output)

                self.assertEqual(refused.returncode, 1)
                self.assertIn(f"{output} was not created by {script}", refused.stderr)
                self.assertEqual((output / "work.txt").read_text(), "mine")


if __name__ == "__main__":
    unittest.main()
