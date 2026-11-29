import importlib.util
import tempfile
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location("compare", Path(__file__).with_name("compare.py"))
compare = importlib.util.module_from_spec(spec)
spec.loader.exec_module(compare)


class ReadRun(unittest.TestCase):
    def test_each_list_gives_its_verdict_and_masked_keeps_its_cause(self):
        with tempfile.TemporaryDirectory() as t:
            t = Path(t)
            (t / "passing.txt").write_text("core-01/a.cp\n")
            (t / "wrong.tsv").write_text("core-01/b.cp\twrong-output\tengine: exit 0\n")
            (t / "refused.tsv").write_text("core-01/c.cp\tcheck: slice\ncore-01/d.cp\tlower: x\n")
            (t / "masked.txt").write_text("core-01/d.cp\n")
            got = compare.read_run(t)
        self.assertEqual(got, {"core-01/a.cp": ("pass", ""), "core-01/b.cp": ("wrong-output", "engine: exit 0"),
                               "core-01/c.cp": ("refused", "check: slice"), "core-01/d.cp": ("masked", "lower: x")})

    def test_a_cache_round_trips(self):
        with tempfile.TemporaryDirectory() as t:
            p = Path(t) / "s" / "verdicts.tsv"
            v = {"a.cp": ("wrong-reject", "check: p:1:1: E0201: x\ty"), "b.cp": ("pass", "")}
            compare.write_tsv(p, v)
            self.assertEqual(compare.read_tsv(p), v)


class Diff(unittest.TestCase):
    def test_kinds_and_owner_of_the_answering_stage(self):
        base = {"a.cp": ("pass", ""), "b.cp": ("refused", "lower: m"), "c.cp": ("wrong-reject", "check: e"),
                "d.cp": ("pass", ""), "e.cp": ("refused", "link: z")}
        tip = {"a.cp": ("wrong-output", "engine: exit 1"), "b.cp": ("pass", ""), "c.cp": ("refused", "own: f"),
               "d.cp": ("pass", ""), "e.cp": ("refused", "link: z"), "n.cp": ("refused", "decls: q"),
               "u.cp": ("pass", "")}
        rows = {r[0]: r[1:3] for r in compare.diff(base, tip, set(base) | {"u.cp"})}
        self.assertEqual(rows, {"a.cp": ["regressed", "E"], "b.cp": ["fixed", "H"], "c.cp": ["changed", "F"],
                                "n.cp": ["new", "C"], "u.cp": ["unrun", "E"]})


if __name__ == "__main__":
    unittest.main()
