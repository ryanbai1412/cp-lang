import importlib.util
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location("rah", Path(__file__).with_name("ratchet_at_head.py"))
rah = importlib.util.module_from_spec(spec)
spec.loader.exec_module(rah)


class RatchetAtHeadTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name) / "repo"
        self.root.mkdir()
        env = dict(os.environ, GIT_AUTHOR_NAME="t", GIT_AUTHOR_EMAIL="t@t", GIT_COMMITTER_NAME="t",
                   GIT_COMMITTER_EMAIL="t@t")
        run = lambda *a: subprocess.run(["git", *a], cwd=self.root, env=env, check=True, capture_output=True)
        run("init", "-q")
        (self.root / "a.txt").write_text("committed\n")
        (self.root / ".gitignore").write_text("target/\n")
        run("add", "a.txt", ".gitignore")
        run("commit", "-q", "-m", "a", "--no-verify")

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def test_a_clean_tree_is_not_dirty(self) -> None:
        self.assertEqual(rah.dirty(self.root), [])

    def test_an_uncommitted_edit_is_measured_as_committed(self) -> None:
        (self.root / "a.txt").write_text("edited, never committed\n")
        (self.root / "new.txt").write_text("untracked\n")
        runs = self.root / "target/cpl-next"
        runs.mkdir(parents=True)
        (runs / "wrong.tsv").write_text("case\tdetail\n")
        os.utime(runs / "wrong.tsv", (1_000_000, 1_000_000))
        self.assertEqual(len(rah.dirty(self.root)), 2)
        wt = rah.head_tree(self.root)
        self.assertEqual((wt / "a.txt").read_text(), "committed\n")
        self.assertFalse((wt / "new.txt").exists())
        self.assertEqual((wt / "target/cpl-next/wrong.tsv").stat().st_mtime, 1_000_000)
        (wt / "stray.txt").write_text("left by a run\n")
        self.assertEqual(rah.head_tree(self.root), wt)
        self.assertFalse((wt / "stray.txt").exists())


if __name__ == "__main__":
    unittest.main()
