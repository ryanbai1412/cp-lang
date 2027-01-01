"""Exercise the performance gate without depending on host timings."""
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import zero_cost as suite


class Comparison(unittest.TestCase):
    def test_existing_misses_still_have_a_ceiling(self):
        baseline = {"hand": 4, "direct": 1}
        times = {"hand": 1, "direct": 4, "cpl": 7}
        self.assertEqual(suite.regressions(times, baseline), {"hand", "direct"})
        with self.assertRaisesRegex(ValueError, "variants"):
            suite.regressions({"hand": 1, "cpl": 4}, baseline)

    def test_the_same_comparison_must_regress_twice(self):
        first = ({"hand": 1, "direct": 1, "cpl": 3}, {})
        second = ({"hand": 3, "direct": 1, "cpl": 3}, {})
        with patch.object(suite, "measure", side_effect=[first, second]):
            _, _, worse = suite.compare(Path("case"), list(first[0]), 5, {"hand": 1, "direct": 1})
        self.assertEqual(worse, {"direct"})

    def test_a_wrong_answer_after_warmup_invalidates_the_run(self):
        outputs = iter(["42", "42", "43", "42"])

        def run(binary, inp, out, timeout):
            Path(out).write_text(next(outputs))
            return 0.01, "ok", 100

        with tempfile.TemporaryDirectory() as tmp, patch.object(suite.bench, "run_once", run):
            with self.assertRaisesRegex(ValueError, "cpl wrong answer on run 1"):
                suite.measure(Path(tmp), ["hand", "cpl"], 1)
