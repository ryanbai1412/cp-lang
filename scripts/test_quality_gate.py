import json
from pathlib import Path
import sys
import tempfile
import tomllib
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import quality_gate as gate


class Milestone(unittest.TestCase):
    def test_key_counts_cannot_hide_skips_or_repeated_cases(self):
        with (
            tempfile.TemporaryDirectory() as tmp,
            patch.object(gate, "OUT", Path(tmp)),
            patch.object(gate, "key_ids", return_value=["a", "b"]),
            patch.object(gate.subprocess, "run") as run,
        ):
            run.return_value.returncode = 0

            def execute(cmd, **kwargs):
                if "vitest" in cmd:
                    (gate.OUT / "keys.json").write_text(report)
                return run.return_value

            run.side_effect = execute
            for second in ["b", "a", "other"]:
                cells = ["a", second]
                tests = [dict(title=f"pair.skip: {cell}", status="passed") for cell in cells]
                report = json.dumps({
                    "testResults": [{"assertionResults": tests}], "numPassedTests": 3,
                })
                run.return_value.stdout = "".join(
                    f"{name} keys: 2/2\n{name} cells {json.dumps(cells)}\n"
                    for name in ["Playground", "VS Code"])
                self.assertEqual(len(gate.keys()), 0 if second == "b" else 3)

    def test_feedback_requires_real_evidence_not_just_a_reference(self):
        case = ("member/tail", "completion", "Offer map after a dot.", "damage:top-five:chain/0")
        gap = ("member/first", "completion", "Offer MAX on Int.", "gap")
        proof = {case[-1]}
        self.assertEqual(gate.feedback([case, gap], proof), ["member/first: Offer MAX on Int."])
        for rows in ([], [case, case], [case[:3] + ("damage:top-five:chain/1",)],
                     [("bad name", *case[1:])], [(case[0], "other", *case[2:])], [case[:2] + ("", case[-1])]):
            with self.assertRaises(ValueError):
                gate.feedback(rows, proof)

    def test_review_index_cannot_invent_approval_or_drop_a_snapshot(self):
        reader = gate.reader_batch
        cases = reader.catalogue()
        ledger = reader.validate(cases, reader.rows(reader.ROOT / "reviews.tsv"))
        index = [[name, case["fingerprint"], ledger.get(name, "unreviewed"), case["family"]]
                 for name, case in cases.items()]
        for invalid in (index[:-1], index + index[:1], [index[0][:2] + ["forged", index[0][3]]] + index[1:]):
            with self.assertRaisesRegex(ValueError, "review index"):
                gate.feedback_evidence(invalid)

    def test_feedback_denominator_and_snapshot_links(self):
        rows = gate.feedback_rows()
        groups = tomllib.loads((gate.ROOT / "tests/metrics.toml").read_text())["diag-quality"]
        cases = gate.reader_batch.catalogue()
        self.assertEqual(len(set(row[0] for row in rows)), len(rows))
        for _, _, _, case in rows:
            group, _, name = case.partition(":")
            if group == "snapshot":
                self.assertIn(name, cases)
            elif group == "cursor":
                self.assertTrue((gate.ROOT / f"tests/editor/{name}.cp").is_file())
            else:
                self.assertIn(group, {"gap", "key", *groups})

    def test_measurements_must_cover_the_ratcheted_groups_exactly(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            groups = {"insertions"}
            path = root / "insertions.seen.tsv"
            row = "offered\tinverse/prefix/0\n"
            for bad in ("", row * 2, "offered\t\n", "offered\n"):
                path.write_text(bad)
                with self.assertRaises(ValueError):
                    gate.measured_evidence(root, groups)
            path.write_text(row)
            self.assertEqual(gate.measured_evidence(root, groups), {"insertions:offered:inverse/prefix/0"})
            for wrong in (set(), groups | {"damage"}):
                with self.assertRaises(ValueError):
                    gate.measured_evidence(root, wrong)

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
                if action in {"peak_memory", "ready_to_type_cold", "ready_to_type_warm"}:
                    conditions = ["all"]
                if action == "warm_run":
                    conditions = ["clean"]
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
                   fixture="500-lines", condition="clean", samples=[1] * 100)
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

    def test_stalls_cover_every_key_in_the_same_client_and_slice(self):
        budgets = {key: cap for key, cap in gate.limits().items()
                   if key[1] in {"input_stall", "key_to_paint"}}
        rows = [dict(clock=c, action=a, unit=u, fixture="500-lines", condition=k, samples=[1] * 20)
                for c, a, _, u in budgets for k in ("clean", "broken")]
        data = dict(revision="r", runner="machine", profile="optimized", series=rows)
        self.assertEqual(gate.performance(data, "r", budgets), [])
        stall = next(row for row in rows if row["action"] == "input_stall")
        for change in (dict(samples=[1]), dict(fixture="200-lines"), dict(samples=[1] * 19 + [100])):
            altered = [row | change if row is stall else row for row in rows]
            self.assertTrue(gate.performance(dict(data, series=altered), "r", budgets))

    def test_no_pooled_queries_or_partial_nonediting_results(self):
        for clock, action, condition in [("editor_native", "hover", "all"),
                                         ("developer", "main_ci", "clean"),
                                         ("editor_playground", "ready_to_type_cold", "broken")]:
            row = dict(clock=clock, action=action, condition=condition, fixture="500-lines",
                       samples=[1] * 20, unit="ms")
            data = dict(revision="r", runner="machine", profile="optimized", series=[row])
            with self.assertRaisesRegex(ValueError, "condition"):
                gate.performance(data, "r", {(clock, action, "max", "ms"): 100})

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
