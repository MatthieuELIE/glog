import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import repos


class Ensure(unittest.TestCase):
    def test_ensure_rebuilds_a_folder_left_without_head_or_config(self):
        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root)
        (root / "repo-smoke" / "objects").mkdir(parents=True)

        with mock.patch.object(repos, "ROOT", root):
            path = repos.ensure("smoke")

        verified = subprocess.run(["git", "rev-parse", "--verify", "main"], cwd=path, capture_output=True)
        self.assertEqual(verified.returncode, 0)

    def test_ensure_fails_before_building_when_the_repository_folder_cannot_be_removed(self):
        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root)
        (root / "repo-smoke").touch()

        with mock.patch.object(repos, "ROOT", root), self.assertRaises(NotADirectoryError):
            repos.ensure("smoke")

        self.assertFalse((root / "repo-smoke.partial").exists())

    def test_ensure_fails_when_the_partial_folder_cannot_be_removed(self):
        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root)
        (root / "repo-smoke.partial").touch()

        with mock.patch.object(repos, "ROOT", root), self.assertRaises(NotADirectoryError):
            repos.ensure("smoke")


if __name__ == "__main__":
    unittest.main()
