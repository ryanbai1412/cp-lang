"""scripts/lane-queue.sh against a throwaway remote: a batch lands, and a branch the new tip
no longer takes is reported at once."""

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent


def git(cwd, *args):
    return subprocess.run(["git", *args], cwd=cwd, check=True, capture_output=True, text=True).stdout


class LaneQueueTest(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp)
        git(self.tmp, "init", "-q", "--bare", "-b", "lane-j-check", str(self.tmp / "remote.git"))
        seed = self.clone("seed")
        (seed / "scripts").mkdir()
        shutil.copy(HERE / "lane-queue.sh", seed / "scripts" / "lane-queue.sh")
        (seed / "scripts" / "debt-ratchet.py").write_text("")
        (seed / "f.txt").write_text("one\n")
        self.commit(seed, "seed")
        git(seed, "push", "-q", "origin", "HEAD:lane-j-check")
        git(self.tmp / "remote.git", "symbolic-ref", "HEAD", "refs/heads/lane-j-check")

    def clone(self, name):
        path = self.tmp / name
        git(self.tmp, "clone", "-q", str(self.tmp / "remote.git"), str(path))
        git(path, "config", "user.email", "t@example.com")
        git(path, "config", "user.name", "t")
        return path

    def commit(self, repo, msg):
        git(repo, "add", "-A")
        git(repo, "commit", "-q", "--no-verify", "-m", msg)

    def queue(self, name, path, text):
        lane = self.clone(name)
        (lane / path).write_text(text)
        self.commit(lane, name)
        git(lane, "push", "-q", "origin", f"HEAD:queue/{name}")

    def run_once(self, **env):
        runner = self.clone("runner")
        ran = subprocess.run(["bash", "scripts/lane-queue.sh", "--once"], cwd=runner,
                             env={**os.environ, **env}, capture_output=True, text=True, timeout=300)
        return runner, ran

    def test_a_clean_batch_lands_and_a_branch_the_new_tip_breaks_is_reported_at_once(self):
        self.queue("a", "f.txt", "a\n")
        self.queue("c", "g.txt", "c\n")
        self.queue("b", "f.txt", "b\n")
        notes = self.tmp / "notes"
        notify = self.tmp / "notify"
        notify.write_text(f'#!/bin/sh\nprintf "%s\\n" "$1" >> {notes}\n')
        notify.chmod(0o755)
        runner, ran = self.run_once(CPL_QUEUE_NOTIFY=str(notify))
        self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
        heads = git(runner, "ls-remote", "--heads", "origin")
        self.assertNotIn("queue/a", heads)
        self.assertNotIn("queue/c", heads)
        self.assertIn("queue/b", heads)
        git(runner, "fetch", "-q", "origin")
        self.assertEqual(git(runner, "show", "origin/lane-j-check:f.txt"), "a\n")
        self.assertEqual(git(runner, "show", "origin/lane-j-check:g.txt"), "c\n")
        rows = (runner / "target/lane-queue/conflicts.tsv").read_text().splitlines()
        self.assertEqual(len(rows), 1, rows)
        _, branch, head, tip, files = rows[0].split("\t")
        self.assertEqual((branch, files), ("queue/b", "f.txt"))
        self.assertEqual(head, git(runner, "rev-parse", "origin/queue/b").strip())
        self.assertEqual(tip, git(runner, "rev-parse", "origin/lane-j-check").strip())
        self.assertEqual(notes.read_text().splitlines(), rows)
        # Parked: the next pass neither gates it nor reports it again.
        runner2 = self.tmp / "runner"
        again = subprocess.run(["bash", "scripts/lane-queue.sh", "--once"], cwd=runner2,
                               capture_output=True, text=True, timeout=300)
        self.assertEqual(again.returncode, 0, again.stdout + again.stderr)
        self.assertNotIn("gating", again.stdout)
        self.assertEqual(len((runner2 / "target/lane-queue/conflicts.tsv").read_text().splitlines()), 1)


if __name__ == "__main__":
    unittest.main()
