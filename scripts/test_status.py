"""status.py --staged: the commit hook rewrites and stages a stale plan/STATUS.md."""
import importlib.util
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


if __name__ == "__main__":
    unittest.main()
