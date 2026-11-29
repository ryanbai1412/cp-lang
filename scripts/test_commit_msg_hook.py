"""The commit-msg hook's rules, run against a scratch repo."""

import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

HOOK = Path(__file__).resolve().parent.parent / ".githooks" / "commit-msg"


def _hook(path: str, message: str) -> int:
    with tempfile.TemporaryDirectory() as t:
        subprocess.run(["git", "-C", t, "init", "-q"], check=True)
        f = Path(t) / path
        f.parent.mkdir(parents=True)
        f.write_text("x\n")
        subprocess.run(["git", "-C", t, "add", path], check=True)
        hook = Path(t) / "commit-msg"
        shutil.copy(HOOK, hook)
        msg = Path(t) / "MSG"
        msg.write_text(f"check: a change\n\n{message}\nLane: G\nDomain: compiler\n")
        return subprocess.run(["bash", str(hook), str(msg)], cwd=t, capture_output=True).returncode


class WholeCorpusPaths(unittest.TestCase):
    SKIP = "Skipped: whole-corpus run, coordinator rule (focus set instead)"

    def test_a_focus_set_skip_is_refused_for_the_oracle_unifier_and_engine(self):
        for path in ("crates/cpl-next-interp/src/lib.rs", "crates/cpl-next-check/src/unify.rs",
                     "crates/cpl-next-engine/src/exec.rs", "crates/cpl-next/src/bin/cpl-next-oracle.rs"):
            self.assertEqual(_hook(path, self.SKIP), 1, path)

    def test_elsewhere_the_skip_and_the_paths_alone_pass(self):
        self.assertEqual(_hook("crates/cpl-next-cpp/src/lib.rs", self.SKIP), 0)
        self.assertEqual(_hook("crates/cpl-next-engine/src/exec.rs", ""), 0)


if __name__ == "__main__":
    unittest.main()
