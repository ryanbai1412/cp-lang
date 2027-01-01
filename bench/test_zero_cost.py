"""Exercise the performance gate without depending on host timings."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import zero_cost as suite
import contest_storage


class Storage(unittest.TestCase):
    def test_storage_profiles_the_timed_source_even_outside_contest_families(self):
        source = suite.SUITE / "top_two_fold" / "abstract.cp"
        times = {"hand": 1, "direct": 1, "cpl": 1}
        with patch.object(sys, "argv", ["bench", "top_two_fold", "--storage", "profiler"]), \
                patch.object(suite, "build", return_value=(list(times), source)), \
                patch.object(suite, "measure", return_value=(times, times)), \
                patch.object(contest_storage, "check", return_value=1) as check, \
                patch.object(subprocess, "check_output", return_value="g++"), patch("builtins.print"):
            self.assertEqual(suite.main(), 1)
            self.assertEqual(check.call_args.args[1], {"top_two_fold": source})

    def test_every_timed_program_has_storage_limits(self):
        limits = json.loads(contest_storage.LIMITS.read_text())
        self.assertEqual(limits.keys(), suite.inventory())
        for costs in limits.values():
            self.assertTrue(costs)
            self.assertLessEqual(costs.keys(), set(contest_storage.METRICS))
            self.assertTrue(all(type(value) is int and value > 0 for value in costs.values()))

    def test_new_copy_at_an_unknown_line_fails_even_if_timing_passes(self):
        report = "line allocated_bytes copied_bytes allocations clones\n0 128 64 2 1\n7 8 0 1 0"
        sites = contest_storage.counters(report)
        self.assertEqual(sites["copied_bytes"], {0: 64, 7: 0})
        with patch.object(contest_storage, "profile", return_value=sites), \
                patch.object(contest_storage.bench, "big_stack"), patch("builtins.print") as output:
            self.assertEqual(contest_storage.check(Path(), {"new": None}, None, None, 1), 1)
            output.assert_any_call("- new copied_bytes 64 (limit 0). Active line 0 accounted for 64.")

    def test_zero_copy_growth_is_checked_by_bytes_and_count_independently(self):
        costs = contest_storage.counters(
            "line allocated_bytes copied_bytes allocations clones\n2 80 0 1 0\n7 20 0 3 0")
        limits = {"allocated_bytes": 100, "allocations": 4}
        self.assertEqual(list(contest_storage.overages(costs, limits)), [])
        self.assertEqual(list(contest_storage.overages(costs, {})), [
            "allocated_bytes 100 (limit 0). Active line 2 accounted for 80.",
            "allocations 4 (limit 0). Active line 7 accounted for 3.",
        ])

    def test_missing_report_is_not_zero_copies(self):
        with self.assertRaisesRegex(ValueError, "missing storage report"):
            contest_storage.counters("")

    def test_storage_run_must_reproduce_reference_answer(self):
        result = subprocess.CompletedProcess([], 0, b"43\n", b"")
        with tempfile.TemporaryDirectory() as tmp, patch.object(subprocess, "run", return_value=result):
            directory = Path(tmp)
            (directory / "input").touch()
            (directory / "hand.out").write_text("42\n")
            with self.assertRaisesRegex(ValueError, "disagrees"):
                contest_storage.profile(directory, "port.cp", "cpl-dev", "storage")


class Comparison(unittest.TestCase):
    def test_runtime_and_peak_come_from_the_child_report(self):
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            wrapper = directory / "measure"
            wrapper.write_text('#!/bin/sh\necho "32768 12345" > "$1"\n')
            wrapper.chmod(0o700)
            with patch.object(suite.bench, "launcher", return_value=wrapper):
                result = suite.bench.run_once("program", wrapper, directory / "out", 5)
            self.assertEqual(result, (0.012345, "ok", 32 if sys.platform == "darwin" else 32768))

    def test_contest_inventory_counts_distinct_workloads(self):
        names = [name for family in suite.FAMILIES.values() for name in family]
        self.assertEqual(len(names), len(set(names)))
        self.assertTrue(suite.MATCHED.isdisjoint(suite.REGRESSION_ONLY))
        self.assertGreaterEqual(len(suite.MATCHED), 200)
        baseline = json.loads(Path(suite.__file__).with_suffix(".json").read_text())
        self.assertEqual(baseline.keys(), suite.inventory())
        packages = {p.id: p for p in suite.bench.problems(ids=suite.CONTEST)}
        self.assertEqual(packages.keys(), suite.CONTEST)
        for name, package in packages.items():
            with self.subTest(name=name):
                self.assertTrue(package.port)
                self.assertFalse(package.interactor)
                self.assertFalse((package.dir / "checker.py").exists())
                self.assertIn("--max", (package.dir / "gen.py").read_text())

    def test_unmatched_cases_still_gate_regressions(self):
        name = next(iter(suite.REGRESSION_ONLY))
        times = {"hand": 1, "cpl": 4}
        worse = suite.regressions(times, {"hand": 2})
        self.assertEqual(worse, {"hand"})
        with patch("builtins.print"):
            self.assertFalse(suite.report(name, times, {"hand": 1, "cpl": 1}, worse))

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
