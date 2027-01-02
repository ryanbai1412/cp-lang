from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import reader_batch as reader


class Reader(unittest.TestCase):
    def test_matches_snapshot_verdict_fingerprint(self):
        self.assertEqual(reader.fingerprint("original"), "39c834ff26034cb6")

    def test_blind_view_does_not_reveal_the_repair(self):
        cases = reader.catalogue()
        for case in cases.values():
            self.assertNotIn("--- intended ---", case["shown"])
            self.assertNotIn("--- gates ---", case["shown"])
            self.assertIn("--- gates ---", case["answer"])
        self.assertIn("--- input ---", cases["runtime/R0501"]["program"])
        self.assertIn("control", cases["warning/append"]["answer"])
        groups = {name.split("/")[0] for name in cases}
        selected = reader.batch(cases, {})
        self.assertEqual(len(selected), len(groups))
        self.assertEqual(selected, reader.batch(dict(reversed(cases.items())), {}))

    def test_a_review_is_not_transferred_to_a_neighbour(self):
        cases = {"kind/a": {"fingerprint": "123"}, "kind/b": {"fingerprint": "456"}}
        row = ["kind/a", "123", "approved", "reader", "2027-01-02", "clear"]
        seen = reader.validate(cases, [row])
        self.assertFalse(reader.batch(cases, seen))
        self.assertEqual(reader.batch(cases, seen, "kind"), [cases["kind/b"]])
        for index, bad in enumerate(["kind/b", "old", "yes", "", "2027-02-30", " "]):
            with self.assertRaises(ValueError):
                reader.validate(cases, [row[:index] + [bad] + row[index + 1:]])
        with self.assertRaises(ValueError):
            reader.validate(cases, [row, row])
