import importlib.util
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location("status", Path(__file__).with_name("status.py"))
status = importlib.util.module_from_spec(spec)
spec.loader.exec_module(status)


class SkippedTableTest(unittest.TestCase):
    def test_counts_trailers_per_lane_per_day(self) -> None:
        log = "\n".join([
            "2026-11-23\x1fperf\x1fbudget, ran over",
            "2026-11-23\x1fperf\x1fa\x1eb",
            "2026-11-23\x1finfra\x1f",
            "2026-11-22\x1f\x1fdocs, late",
        ])
        self.assertEqual(status.skipped_table(log), [
            "| Day | Lane | Skipped |", "|---|---|---|",
            "| 2026-11-23 | perf | 3 |", "| 2026-11-22 | none | 1 |"])

    def test_no_trailers_says_none(self) -> None:
        self.assertEqual(status.skipped_table("2026-11-23\x1finfra\x1f\n"), ["None."])


class WrittenSkippedTableTest(unittest.TestCase):
    def test_a_shallow_clone_rewrites_the_section_unchanged(self) -> None:
        intro = ["Process costing more than 10% of a change is skipped with a trailer",
                 "(`handbook/process/handbook-and-rfcs.md`); this counts them."]
        table = ["| Day | Lane | Skipped |", "|---|---|---|", "| 2026-11-23 | perf | 3 |"]
        text = "\n".join(["# Status", "", status.SKIPPED_HEAD, "", *intro, "", *table, "",
                          "## Open questions (`plan/QUESTIONS.md`)", "", "- q", ""])
        self.assertEqual(status.written_skipped_table(text), table)

    def test_no_section_or_no_table_says_none(self) -> None:
        self.assertEqual(status.written_skipped_table(""), ["None."])
        self.assertEqual(status.written_skipped_table(f"{status.SKIPPED_HEAD}\n\nNone.\n"), ["None."])


class CausesTest(unittest.TestCase):
    def test_counts_not_passing_cases_by_code_and_std_site(self) -> None:
        import tempfile
        from unittest import mock
        with tempfile.TemporaryDirectory() as d:
            lists = Path(d)
            (lists / "wrong.tsv").write_text(
                "a.cp\twrong-reject\tcheck: std.graph:55:29: E0302: expected `V`, found `Self`\n"
                "b.cp\twrong-reject\tcheck: std.graph:55:29: E0302: expected `K`, found `Self`\n"
                "c.cp\twrong-output\tmissing [\"x\"]\n")
            (lists / "refused.tsv").write_text("d.cp\tcheck: program:6:1: slice: type `Value`\n")
            (lists / "masked.txt").write_text("e.cp\n")
            self.assertEqual(status.cause("refused", "check: program:6:1: slice: type `Value`"),
                             ("slice: type `_`", ""))
            with mock.patch.object(status, "site_lane", lambda code, site: "A"):
                got = status.causes(lists, 2)
        self.assertEqual(got[2], "| 2 | wrong-reject | E0302 | std/graph.cp:55 | A | a.cp |")
        self.assertEqual(len(got), 4)


class RatchetRisesTest(unittest.TestCase):
    def test_lists_each_number_that_rose(self) -> None:
        old = '{"next_wrong": 998, "std_shadowed": 18, "gone": 1, "ids": ["a"]}'
        new = '{"next_wrong": 1518, "std_shadowed": 17, "added": 4, "ids": ["a", "b"]}'
        self.assertEqual(status.ratchet_rises(old, new), [("next_wrong", 998, 1518)])

    def test_a_signed_row_makes_a_rise_signed(self) -> None:
        rows = [{"counter": "a", "old": 1, "new": 2, "signed_by": "coordinator", "signed_at": "t"},
                {"counter": "b", "old": 1, "new": 2}]
        self.assertEqual(status.signed_by(rows, "a", 1, 2), "coordinator")
        self.assertIsNone(status.signed_by(rows, "a", 1, 3))
        self.assertIsNone(status.signed_by(rows, "b", 1, 2))

    def test_unreadable_text_lists_nothing(self) -> None:
        self.assertEqual(status.ratchet_rises("", '{"a": 1}'), [])
        self.assertEqual(status.ratchet_rises("{", '{"a": 1}'), [])


if __name__ == "__main__":
    unittest.main()
