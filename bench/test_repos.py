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


if __name__ == "__main__":
    unittest.main()
