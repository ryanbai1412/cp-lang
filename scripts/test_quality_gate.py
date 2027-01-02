from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import quality_gate as gate


class Milestone(unittest.TestCase):
    def test_all_clocks_with_the_real_budget_file(self):
        budgets = gate.limits()
        ports = sorted(p.parent.name for p in (gate.ROOT / "corpus/problems").glob("*/port.cp"))
        data = dict(revision="r", runner="machine", profile="optimized", ports=ports, series=[])
        for clock, action, unit in sorted({(c, a, u) for c, a, _, u in budgets}):
            fixture, conditions, samples = "build", ["all"], [1] * 20
            if clock == "cli":
                fixture, samples = "corpus", [1] * len(ports)
            elif clock.startswith(("editor", "engine")):
                fixture, conditions = "500-lines", ["clean", "broken"]
                if action in ("references", "rename"):
                    fixture = "2000-lines"
                if action == "warm_run" or (clock == "engine_node_wasm" and action == "full_diagnostics"):
                    fixture = "200-lines"
            for condition in conditions:
                data["series"].append(dict(clock=clock, action=action, unit=unit,
                                           fixture=fixture, condition=condition, samples=samples))
        self.assertEqual(gate.performance(data, "r", budgets), [])
        for row in data["series"]:
            if row["action"] == "rename":
                row["fixture"] = "tiny"
        self.assertTrue(gate.performance(data, "r", budgets))
        ports.pop()
        with self.assertRaises(ValueError):
            gate.performance(data, "r", budgets)

    def test_each_action_and_condition_counts_separately(self):
        limits = {("editor_native", "completion", "p95", "ms"): 50}
        row = dict(clock="editor_native", action="completion", unit="ms",
                   fixture="500 lines", condition="clean", samples=[1] * 100)
        data = dict(revision="candidate", runner="machine", profile="optimized", series=[row])
        self.assertIn("broken", gate.performance(data, "candidate", limits)[0])
        data["series"].append(dict(row, condition="broken", samples=[1] * 18 + [50, 100]))
        self.assertEqual(len(gate.performance(data, "candidate", limits)), 1)
        data["series"][1]["samples"] = [1] * 19 + [100]
        self.assertEqual(gate.performance(data, "candidate", limits), [])
        self.assertTrue(gate.performance(data, "candidate", gate.limits()))
        with self.assertRaises(ValueError):
            gate.performance(data, "other", limits)
        data["series"].append(row)
        with self.assertRaises(ValueError):
            gate.performance(data, "candidate", limits)

    def test_max_is_not_p95_and_memory_limit_is_inclusive(self):
        row = dict(clock="engine_node_wasm", action="peak_memory", fixture="ports",
                   unit="mb", condition="all", samples=[1] * 99 + [256])
        data = dict(revision="r", runner="machine", profile="optimized", series=[row])
        limits = {("engine_node_wasm", "peak_memory", "max", "mb"): 256}
        self.assertEqual(gate.performance(data, "r", limits), [])
        row["samples"].append(257)
        self.assertTrue(gate.performance(data, "r", limits))
        for bad in ([], [1], [-1] * 20, [float("nan")] * 20, [True] * 20):
            with self.assertRaises(ValueError):
                gate.measure(bad, "p95")

    def test_replay_rejects_missing_duplicate_stale_and_partial(self):
        plan = [dict(id="p/undo", fingerprint="abc", frames="2")]
        result = dict(id="p/undo", fingerprint="abc", frame_us="5,4", wall_us="12", control="clean")
        self.assertFalse(gate.replay(plan, [result]))
        self.assertTrue(gate.replay(plan, []))
        self.assertTrue(gate.replay(plan, [dict(result, control="broken")]))
        for rows in ([result, result], [dict(result, fingerprint="old")], [dict(result, frame_us="5")]):
            with self.assertRaises((ValueError, KeyError)):
                gate.replay(plan, rows)

    def test_approval_does_not_hide_a_rejection_or_missing_kind(self):
        cases = [("wrong/a", "a", "approved", "args"), ("wrong/b", "b", "unreviewed", "args")]
        self.assertFalse(gate.reviews(cases))
        cases.extend([("wrong/c", "c", "rejected", "args"), ("extra/d", "d", "unreviewed", "args")])
        self.assertEqual(len(gate.reviews(cases)), 2)
