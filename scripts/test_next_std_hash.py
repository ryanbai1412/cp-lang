import importlib.util
import stat
import tempfile
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location("nsh", Path(__file__).with_name("next_std_hash.py"))
nsh = importlib.util.module_from_spec(spec)
spec.loader.exec_module(nsh)


class StdHash(unittest.TestCase):
    def tree(self, d: Path) -> None:
        (d / "std/geo").mkdir(parents=True)
        (d / "std/seq.cp").write_text("fn a() {}\n")
        (d / "std/geo/hull.cp").write_text("fn b() {}\n")

    def binary(self, d: Path, prints: str) -> Path:
        b = d / "cpl-next"
        b.write_text(f"#!/bin/sh\necho {prints}\n")
        b.chmod(b.stat().st_mode | stat.S_IEXEC)
        return b

    def test_a_binary_with_the_checkouts_std_passes(self):
        with tempfile.TemporaryDirectory() as t:
            d = Path(t)
            self.tree(d)
            self.assertIsNone(nsh.refusal(self.binary(d, nsh.tree_hash(d / "std")), d))

    def test_a_binary_from_another_std_is_refused(self):
        with tempfile.TemporaryDirectory() as t:
            d = Path(t)
            self.tree(d)
            b = self.binary(d, nsh.tree_hash(d / "std"))
            (d / "std/seq.cp").write_text("fn a() { same() }\n")
            self.assertIn("another checkout's std", nsh.refusal(b, d))

    def test_module_names_order_the_hash(self):
        with tempfile.TemporaryDirectory() as t:
            d = Path(t)
            self.tree(d)
            h = nsh.tree_hash(d / "std")
            (d / "std/geo/hull.cp").rename(d / "std/hull.cp")
            self.assertNotEqual(h, nsh.tree_hash(d / "std"))


if __name__ == "__main__":
    unittest.main()
