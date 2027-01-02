"""status.py --staged: the commit hook rewrites and stages a stale plan/STATUS.md."""
import importlib.util
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("status", ROOT / "scripts" / "status.py")
status = importlib.util.module_from_spec(spec)
spec.loader.exec_module(status)


class Git:
    def __init__(self, unstaged=()):
        self.unstaged, self.calls = list(unstaged), []

    def __call__(self, *args):
        self.calls.append(args)
        return "\n".join(self.unstaged) if args[0] == "diff" else ""


def render_reading(rel):
    def render():
        (status.ROOT / rel).read_text()
        return "fresh\n"
    return render


class Staged(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.out = Path(self.dir.name) / "STATUS.md"

    def tearDown(self):
        self.dir.cleanup()

    def test_a_stale_file_is_rewritten_and_staged(self):
        self.out.write_text("stale\n")
        git = Git()
        self.assertEqual(status.staged(self.out, render_reading("plan/QUESTIONS.md"), git), 0)
        self.assertEqual(self.out.read_text(), "fresh\n")
        self.assertIn(("add", "--", str(self.out)), git.calls)

    def test_a_current_file_is_left_alone(self):
        self.out.write_text("fresh\n")
        git = Git(["plan/QUESTIONS.md"])
        self.assertEqual(status.staged(self.out, render_reading("plan/QUESTIONS.md"), git), 0)
        self.assertEqual(git.calls, [])

    def test_an_unstaged_input_it_read_refuses(self):
        self.out.write_text("stale\n")
        git = Git(["plan/QUESTIONS.md", "README.md"])
        self.assertEqual(status.staged(self.out, render_reading("plan/QUESTIONS.md"), git), 1)
        self.assertEqual(self.out.read_text(), "stale\n")
        self.assertNotIn("add", [c[0] for c in git.calls])

    def test_an_unstaged_file_it_did_not_read_is_ignored(self):
        self.out.write_text("stale\n")
        git = Git(["README.md"])
        self.assertEqual(status.staged(self.out, render_reading("plan/QUESTIONS.md"), git), 0)

    def test_the_real_render_reads_its_inputs(self):
        _, reads = status.render_reads()
        self.assertIn("plan/QUESTIONS.md", reads)
        self.assertIn("plan/domains/idioms/metrics.toml", reads)
        self.assertIn("tests/corpus.tsv", reads)

    def test_the_commit_hook_runs_it(self):
        self.assertIn("python3 scripts/status.py --staged", (ROOT / ".githooks/pre-commit").read_text())

    def test_hook_rereads_the_active_index_after_a_lock(self):
        env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        # Release a real lock at the first wait, without a timing race.
        script = """
            set -eu
            source "$1"
            git init -q
            export GIT_INDEX_FILE="$PWD/alternate"
            echo before > file
            git add file
            before=$(write_tree)
            sleep() { mv "$GIT_INDEX_FILE.lock" "$GIT_INDEX_FILE"; }
            cp "$GIT_INDEX_FILE" "$GIT_INDEX_FILE.lock"
            [[ $(write_tree) == "$before" ]]
            echo after > file
            GIT_INDEX_FILE="$GIT_INDEX_FILE.lock" git add file
            after=$(write_tree)
            [[ "$after" != "$before" && "$after" == "$(git write-tree)" ]]
            sleep() { :; }
            touch "$GIT_INDEX_FILE.lock"
            if write_tree 2>/dev/null; then exit 1; fi
            [[ -e "$GIT_INDEX_FILE.lock" ]]
        """
        subprocess.run(["bash", "-c", script, "test", ROOT / ".githooks/index.sh"],
                       check=True, cwd=self.dir.name, env=env, timeout=10)


if __name__ == "__main__":
    unittest.main()
