import importlib.util
import os
import subprocess
import tempfile
import time
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location("dg", Path(__file__).with_name("disk-guard.py"))
dg = importlib.util.module_from_spec(spec)
spec.loader.exec_module(dg)


def git(cwd, *args):
    subprocess.run(["git", "-C", str(cwd), *args], check=True, capture_output=True)


class DiskGuard(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        t = Path(self.tmp.name)
        self.main, self.idle, self.used = t / "main", t / "idle", t / "used"
        self.main.mkdir()
        git(self.main, "init", "-q")
        git(self.main, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "x")
        for wt in (self.idle, self.used):
            git(self.main, "worktree", "add", "-q", "--detach", str(wt))
            (wt / "target/debug/incremental").mkdir(parents=True)
            (wt / "target/debug/incremental/blob").write_bytes(b"x" * 4096)
        self.now = time.time() + 10 * 3600

    def tearDown(self):
        self.tmp.cleanup()

    def test_an_idle_worktrees_target_goes_and_a_busy_ones_stays(self):
        done = dg.guard(self.main, 6, 2, False, now=self.now, cwds=[str(self.used / "crates")])
        self.assertEqual(len(done), 1)
        self.assertFalse((self.idle / "target").exists())
        self.assertTrue((self.used / "target").exists())

    def test_a_recent_worktree_keeps_its_target_but_not_an_oversized_cache(self):
        done = dg.guard(self.main, 6, 1 / 2**20, False, now=time.time(), cwds=[])
        self.assertEqual(len(done), 2)
        self.assertTrue((self.idle / "target").exists())
        self.assertFalse((self.idle / "target/debug/incremental").exists())

    def test_dry_prunes_nothing(self):
        self.assertEqual(len(dg.guard(self.main, 6, 2, True, now=self.now, cwds=[])), 2)
        self.assertTrue((self.idle / "target").exists())
