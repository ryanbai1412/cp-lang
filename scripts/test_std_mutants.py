import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import std_mutants as sm  # noqa: E402


class SitesTest(unittest.TestCase):
    def test_strings_and_comments_are_not_mutated(self) -> None:
        got = [m[3] for m in sm.line_mutants('    assert a < b, "x < y" // p < q')]
        self.assertEqual(got, ['    assert a <= b, "x < y" // p < q'])

    def test_each_operator_at_each_place_once(self) -> None:
        got = sm.line_mutants("    if not a and x == y + 1: return true")
        self.assertEqual(sorted((c, w, n) for c, w, n, _ in got),
                         [(8, "not", "nothing"), (14, "and", "or"), (20, "==", "!="),
                          (25, "+", "-"), (37, "true", "false")])
        self.assertIn("    if a and x == y + 1: return true", [m[3] for m in got])

    def test_a_declaration_line_is_mutated_only_in_its_body(self) -> None:
        self.assertEqual(sm.line_mutants("pub fn f<T: A + B>(x: T) -> Int:"), [])
        got = sm.line_mutants("    pub fn g(self, x: Int = 1 + 2) -> Int = x + 1")
        self.assertEqual([m[3] for m in got], ["    pub fn g(self, x: Int = 1 + 2) -> Int = x - 1"])
        self.assertEqual(sm.line_mutants("@inline(a + b)"), [])

    def test_test_fns_are_test_code(self) -> None:
        lines = ["pub fn f() = 1 + 1", "@test", "fn t():", "    assert f() == 2", "", "pub fn g() = 2 + 2"]
        self.assertEqual(sm.test_fn_lines(lines), {1, 2, 3, 4})

    def test_the_item_is_the_enclosing_top_level_fn_or_type(self) -> None:
        lines = ["pub struct Fen<T>:", "    t: List<T>", "impl<T> Fen<T>:", "    pub fn add(self):",
                 "        x += 1", "impl<T: Add> Show for Fen<T>:", "    fn show(self) = 1", "pub fn lone() = 1"]
        self.assertEqual([sm.item_at(lines, i) for i in (1, 4, 6, 7)], ["Fen", "Fen", "Fen", "lone"])

    def test_diff_gives_the_new_sides_lines(self) -> None:
        diff = ("diff --git a/std/a.cp b/std/a.cp\n--- a/std/a.cp\n+++ b/std/a.cp\n@@ -3,0 +4,2 @@\n+x\n+y\n"
                "@@ -9 +11 @@\n-z\n+w\n--- a/std/gone.cp\n+++ /dev/null\n@@ -1 +0,0 @@\n-q\n")
        self.assertEqual(sm.parse_diff(diff), {"a.cp": {4, 5, 11}})

    def test_shards_cover_every_mutant_once(self) -> None:
        ms = list(range(10))
        self.assertEqual(sorted(x for k in range(3) for x in sm.shard(ms, f"{k}/3")), ms)
        self.assertEqual(sm.shard(ms, None), ms)

    def test_a_case_says_what_it_expects(self) -> None:
        self.assertEqual(sm.expectation('// expect: ok, output "1\\n2"\n'), ("ok", "1\n2"))
        self.assertEqual(sm.expectation("// expect: ok\n"), ("ok", None))
        self.assertEqual(sm.expectation("// expect: R0201 (checked)\n"), ("R0201", None))


class CopyTest(unittest.TestCase):
    def test_a_copy_holds_every_std_file(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            std = sm.copy_std(Path(tmp) / "c")
            self.assertEqual(sorted(p.name for p in std.glob("*.cp")), sorted(p.name for p in sm.STD.glob("*.cp")))


OK = sm.Run(0, "3\n", "")


class FakeRunner(sm.Runner):
    """Cases a, b of module m.cp; `clean` and `mutant` give each case's run."""

    def __init__(self, clean: dict, mutant: dict) -> None:
        super().__init__("cpl-next")
        self.results = {"clean": clean, "mutant": mutant}

    def cases(self, file):
        return [sm.Case(n, Path(n), "", ("ok", "3")) for n in self.results["clean"]]

    def run(self, case, std, limit):
        return self.results["clean" if std == self.base else "mutant"][case.name]


class MeasuredTest(unittest.TestCase):
    def test_a_module_red_on_clean_std_is_unmeasured_with_its_count_never_killed(self) -> None:
        r = FakeRunner({"a": sm.Run(1, "", "E0302"), "b": OK}, {"a": sm.Run(3, "", "trap: R0101"), "b": OK})
        with tempfile.TemporaryDirectory() as tmp:
            got = sm.run_all([{"file": "m.cp", "line": 1, "text": "x", "name": f"m{k}"} for k in range(3)],
                             r, 1, Path(tmp))
        self.assertEqual(got["unmeasured"], {"m.cp": 3})
        self.assertEqual((got["caught"], got["missed"], got["outcomes"]), (0, 0, []))

    def test_a_module_with_no_case_is_unmeasured(self) -> None:
        self.assertIsNone(FakeRunner({}, {}).clean("m.cp"))


class OutcomeTest(unittest.TestCase):
    def outcome(self, mutant: dict) -> str:
        return FakeRunner({"a": OK, "b": OK}, mutant).outcome({"file": "m.cp"}, Path("/scratch"))

    def test_a_refusal_or_a_failure_inside_cpl_next_is_no_kill(self) -> None:
        for bad in (sm.Run(4, "", "refused"), sm.Run(101, "", "panicked"), sm.Run(-11, "", "")):
            with self.subTest(bad=bad):
                self.assertEqual(self.outcome({"a": bad, "b": OK}), "Unviable")
        self.assertEqual(self.outcome({"a": sm.Run(1, "", "E0302"), "b": OK}), "Unviable")

    def test_a_wrong_output_trap_or_exit_kills(self) -> None:
        for bad in (sm.Run(0, "4\n", ""), sm.Run(3, "3\n", "trap: R0101"), sm.Run(3, "", "")):
            with self.subTest(bad=bad):
                self.assertEqual(self.outcome({"a": OK, "b": bad}), "CaughtMutant")
        self.assertEqual(self.outcome({"a": sm.Run(4, "", ""), "b": sm.Run(0, "", "")}), "CaughtMutant")

    def test_the_same_runs_miss(self) -> None:
        self.assertEqual(self.outcome({"a": OK, "b": OK}), "MissedMutant")

    def test_a_hang_times_out(self) -> None:
        self.assertEqual(self.outcome({"a": sm.Run(None, "", ""), "b": OK}), "Timeout")

    def test_a_run_meets_its_case(self) -> None:
        self.assertTrue(sm.meets(OK, ("ok", "3")))
        self.assertFalse(sm.meets(OK, ("ok", "4")))
        self.assertTrue(sm.meets(sm.Run(3, "", "trap: R0201: line 2"), ("R0201", None)))
        self.assertTrue(sm.meets(sm.Run(1, "", "check: program:1:1: E0302: x"), ("E0302", None)))
        self.assertFalse(sm.meets(sm.Run(4, "", "E0302"), ("E0302", None)))


if __name__ == "__main__":
    unittest.main()
