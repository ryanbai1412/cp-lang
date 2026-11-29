import importlib.util
import tempfile
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location("nlfr", Path(__file__).with_name("next-lists-from-run.py"))
nlfr = importlib.util.module_from_spec(spec)
spec.loader.exec_module(nlfr)


def shard(root: Path, i: int, n: int, **lists: str) -> Path:
    d = root / f"next-lists-{i}-{n}" / f"shard-{i}-of-{n}"
    d.mkdir(parents=True)
    for name in nlfr.NAMES:
        (d / name).write_text(lists.get(name.replace(".", "_").replace("-", "_"), ""))
    return d


class Merge(unittest.TestCase):
    def test_rows_from_every_shard_in_id_byte_order(self):
        with tempfile.TemporaryDirectory() as t:
            t = Path(t)
            dirs = [shard(t, 1, 2, passing_txt="next/b.cp\ncore-01/z.cp\n", wrong_tsv="core-02/a.cp\twrong-accept\tx\n"),
                    shard(t, 2, 2, passing_txt="core-01/a_b.cp\ncore-01/a.cp\n")]
            got = nlfr.merge(dirs)
            self.assertEqual(got["passing.txt"], "core-01/a.cp\ncore-01/a_b.cp\ncore-01/z.cp\nnext/b.cp\n")
            self.assertEqual(got["wrong.tsv"], "core-02/a.cp\twrong-accept\tx\n")

    def test_a_cases_facade_rows_stay_together_in_line_order(self):
        with tempfile.TemporaryDirectory() as t:
            t = Path(t)
            dirs = [shard(t, 1, 2, facade_disagreements_tsv="b.cp\ttype\tx\nb.cp\tdiagnostics\ty\n"),
                    shard(t, 2, 2, facade_disagreements_tsv="a.cp\t*\tz\n")]
            self.assertEqual(nlfr.merge(dirs)["facade-disagreements.tsv"],
                             "a.cp\t*\tz\nb.cp\tdiagnostics\ty\nb.cp\ttype\tx\n")

    def test_a_missing_shard_fails(self):
        with tempfile.TemporaryDirectory() as t:
            with self.assertRaises(SystemExit):
                nlfr.merge([shard(Path(t), 1, 2)])

    def test_a_case_in_two_shards_fails(self):
        with tempfile.TemporaryDirectory() as t:
            t = Path(t)
            with self.assertRaises(SystemExit):
                nlfr.merge([shard(t, 1, 2, passing_txt="a.cp\n"), shard(t, 2, 2, passing_txt="a.cp\n")])

    def test_a_shard_missing_a_list_fails(self):
        with tempfile.TemporaryDirectory() as t:
            t = Path(t)
            a, b = shard(t, 1, 2), shard(t, 2, 2)
            (b / "masked.txt").unlink()
            with self.assertRaises(SystemExit):
                nlfr.merge([a, b])

    def test_a_case_the_run_measured_on_no_list_fails(self):
        with tempfile.TemporaryDirectory() as t:
            t = Path(t)
            a = shard(t, 1, 2, passing_txt="a.cp\n", too_deep_txt="deep.cp\n")
            b = shard(t, 2, 2)
            (a / "times.tsv").write_text("a.cp\t10\ndeep.cp\t20\nr.cp\t5\n")
            (a / "refused.tsv").write_text("r.cp\tslice\n")
            self.assertEqual(nlfr.merge([a, b])["too-deep.txt"], "deep.cp\n")
            (a / "too-deep.txt").write_text("")
            with self.assertRaises(SystemExit):
                nlfr.merge([a, b])



class Sync(unittest.TestCase):
    SETS = {"facade_disagreements_ids": None, "next_split_ids": None, "other_ids": None}

    def test_shrinks_tighten_new_ids_get_trailers_and_rises_stay_red(self):
        baseline = {"next_wrong": 10, "next_refused": 5, "facade_disagreements": 2,
                    "facade_disagreements_ids": ["a.cp\tq", "b.cp\tq"], "next_split": 1, "next_split_ids": ["s.cp"],
                    "other_ids": ["x"]}
        actual = {"next_wrong": 9, "next_refused": 7, "facade_disagreements": 2,
                  "facade_disagreements_ids": ["a.cp\tq", "c.cp\tq"], "next_split": 0, "next_split_ids": [],
                  "other_ids": ["y"]}
        out, trailers, red = nlfr.sync(baseline, actual, self.SETS, {"next_refused"}, "abc123456", {"c.cp": "E"})
        self.assertEqual(out["next_wrong"], 9)
        self.assertEqual(out["next_refused"], 5)
        self.assertEqual(out["facade_disagreements_ids"], ["a.cp\tq", "c.cp\tq"])
        self.assertEqual((out["next_split"], out["next_split_ids"]), (0, []))
        self.assertEqual(out["other_ids"], ["x"])
        self.assertEqual(trailers, ["Regressed: c.cp abc123456 (E)"])
        self.assertEqual(red, ["next_refused 5 -> 7"])

if __name__ == "__main__":
    unittest.main()
