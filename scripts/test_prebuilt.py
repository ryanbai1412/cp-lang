import importlib.util
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest import mock

spec = importlib.util.spec_from_file_location("prebuilt", Path(__file__).with_name("prebuilt.py"))
pb = importlib.util.module_from_spec(spec)
spec.loader.exec_module(pb)

SHA = "0123456789abcdef0123456789abcdef01234567"


def gh(artifact: bool):
    """A stand-in `gh` whose one bin.yml run kept bin-SHA when `artifact`."""
    def run(cmd, **_):
        if cmd[:3] == ["gh", "run", "list"]:
            return subprocess.CompletedProcess(cmd, 0, "77\n", "")
        if cmd[:3] == ["gh", "run", "download"] and artifact:
            dest = Path(cmd[cmd.index("--dir") + 1])
            (dest / "bin").mkdir(parents=True)
            for b in pb.BINARIES:
                (dest / "bin" / b).write_text("")
            return subprocess.CompletedProcess(cmd, 0, "", "")
        return subprocess.CompletedProcess(cmd, 1, "", "no artifact")
    return run


class PrebuiltTest(unittest.TestCase):
    def test_a_sha_is_fetched_once_and_runs_on_its_own_std(self) -> None:
        with tempfile.TemporaryDirectory() as d, mock.patch.object(pb.subprocess, "run", side_effect=gh(True)) as run:
            dest = pb.fetch(SHA, Path(d))
            self.assertEqual(dest, Path(d) / SHA[:12])
            self.assertIn('--std "$here/std"', (dest / "cpl-next").read_text())
            self.assertIn('CPL_STD_DIR="$here/frozen-std"', (dest / "cpl").read_text())
            self.assertTrue((dest / "bin/cpl-next").stat().st_mode & 0o111)
            calls = run.call_count
            self.assertEqual(pb.fetch(SHA, Path(d)), dest)
            self.assertEqual(run.call_count, calls)

    def test_a_sha_without_an_artifact_fails_by_name(self) -> None:
        with tempfile.TemporaryDirectory() as d, mock.patch.object(pb.subprocess, "run", side_effect=gh(False)):
            with self.assertRaises(SystemExit) as e:
                pb.fetch(SHA, Path(d))
            self.assertIn(f"bin-{SHA}", str(e.exception))


if __name__ == "__main__":
    unittest.main()
