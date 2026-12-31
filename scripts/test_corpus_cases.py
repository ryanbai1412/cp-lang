#!/usr/bin/env python3
"""Unit tests for scripts/corpus.py's case making and judging, which release-1 cpl leaves to it."""
import importlib.util
import os
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

SCRIPT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "corpus.py")
SPEC = importlib.util.spec_from_file_location("corpus", SCRIPT)
assert SPEC and SPEC.loader
MOD = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MOD)


def script(path, text):
    Path(path).write_text(text)
    os.chmod(path, os.stat(path).st_mode | stat.S_IXUSR)
    return str(path)


class CasesTest(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(__import__("shutil").rmtree, self.tmp, True)
        self.binary = MOD.binary
        self.addCleanup(setattr, MOD, "binary", self.binary)

    def test_base_comparison_only_credits_reproduced_findings(self):
        self.addCleanup(setattr, MOD, "ROOT", MOD.ROOT)
        MOD.ROOT = str(self.tmp)
        env = {key: val for key, val in os.environ.items() if not key.startswith("GIT_")}
        env.update(GIT_AUTHOR_NAME="fixture", GIT_AUTHOR_EMAIL="test@example.org",
                   GIT_COMMITTER_NAME="fixture", GIT_COMMITTER_EMAIL="test@example.org")
        subprocess.run(["git", "init", "-q", self.tmp], check=True, env=env)
        subprocess.run(["git", "commit", "-qm", "base", "--allow-empty"], cwd=self.tmp, check=True, env=env)
        found = ["check old rejected", "check new rejected"]

        def rerun(cmd, cwd, env, **kwargs):
            self.assertEqual(Path(env["CPL_STD_DIR"]), cwd / "std")
            self.assertTrue((cwd / ".git").exists())
            if cmd[0] == "cargo":
                return subprocess.CompletedProcess(cmd, 0)
            self.assertEqual(cmd[3:5], ["new", "old"])
            return subprocess.CompletedProcess(cmd, 1, "check old rejected\ncheck unrelated rejected\n")

        self.assertEqual(MOD.base_findings(found, ["check"], "HEAD", "cpl", rerun), {found[0]})
        failure = subprocess.CompletedProcess([], 2, "", "build failed")
        self.assertFalse(MOD.base_findings(found, ["check"], "HEAD", "cpl", lambda *a, **kw: failure))
        trees = subprocess.check_output(["git", "worktree", "list", "--porcelain"], cwd=self.tmp, env=env)
        self.assertEqual(trees.count(b"worktree "), 1)

    def package(self, tests, gen=None, interactor=None):
        d = self.tmp / "p1"
        d.mkdir()
        (d / "tests.toml").write_text(tests)
        if gen:
            (d / "gen.py").write_text(gen)
        ref = d / "orig.cpp"
        ref.write_text("// doubles each number\n")
        # The accepted C++ stands in as a script: these tests need no g++.
        MOD.binary = lambda src: script(self.tmp / "ref", "#!/bin/sh\nawk '{for(i=1;i<=NF;i++) printf \"%d \", 2*$i; print \"\"}'\n")
        return SimpleNamespace(id="p1", dir=d, tests=d / "tests.toml", gen=(d / "gen.py") if gen else None,
                               interactor=interactor, reference=lambda: ref)

    def test_makes_inputs_answers_and_max_markers(self):
        pkg = self.package('[[case]]\ninput = "1 2\\r\\n"\n\n[[case]]\nseed = 3\nsize = 4\n\n'
                           '[[case]]\nargs = ["--max"]\n',
                           gen="import sys\nprint(*sys.argv[1:])\n")
        out = self.tmp / "out"
        MOD.make_cases(pkg, out)
        d = out / "p1"
        self.assertEqual((d / "01.in").read_text(), "1 2\n")
        self.assertEqual((d / "01.ans").read_text(), "2 4 \n")
        self.assertEqual((d / "02.in").read_text(), "3 4\n")
        self.assertEqual((d / "03.in").read_text(), "--max\n")
        self.assertEqual(sorted(p.name for p in d.glob("*.max")), ["03.max"])
        self.assertEqual(sorted(p.name for p in out.iterdir()), ["p1"])

    def test_remakes_only_when_an_input_changes(self):
        pkg = self.package('[[case]]\ninput = "5"\n')
        out = self.tmp / "out"
        MOD.make_cases(pkg, out)
        (out / "p1" / "01.ans").write_text("kept\n")
        MOD.make_cases(pkg, out)
        self.assertEqual((out / "p1" / "01.ans").read_text(), "kept\n")
        pkg.tests.write_text('[[case]]\ninput = "6"\n')
        MOD.make_cases(pkg, out)
        self.assertEqual((out / "p1" / "01.ans").read_text(), "12 \n")

    def test_a_failing_reference_names_the_case_and_keeps_the_old_cases(self):
        pkg = self.package('[[case]]\ninput = "5"\n')
        out = self.tmp / "out"
        MOD.make_cases(pkg, out)
        pkg.tests.write_text('[[case]]\ninput = "5"\n\n[[case]]\ninput = "6"\n')
        MOD.binary = lambda src: script(self.tmp / "bad", "#!/bin/sh\ngrep -q 6 && exit 7\necho ok\n")
        with self.assertRaises(MOD.ReferenceFails) as e:
            MOD.make_cases(pkg, out)
        self.assertIn("exits 7 on case 02", str(e.exception))
        self.assertEqual((out / "p1" / "01.ans").read_text(), "10 \n")

    def test_an_interactive_package_has_no_answers(self):
        pkg = self.package('[[case]]\ninput = "5"\n', interactor=self.tmp / "i.py")
        MOD.make_cases(pkg, self.tmp / "out")
        self.assertEqual(sorted(p.name for p in (self.tmp / "out" / "p1").glob("0*")), ["01.in"])

    def test_a_case_with_two_sources_is_refused(self):
        pkg = self.package('[[case]]\ninput = "5"\nseed = 1\nsize = 2\n')
        with self.assertRaisesRegex(RuntimeError, "case 01"):
            MOD.make_cases(pkg, self.tmp / "out")


class JudgeTest(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(__import__("shutil").rmtree, self.tmp, True)
        # A stand-in cpl: `check` passes, `run FILE` runs FILE as Python.
        self.cpl = script(self.tmp / "cpl", '#!/bin/sh\n[ "$1" = check ] && exit 0\nexec python3 "$2"\n')
        self.cases = self.tmp / "cases"
        self.cases.mkdir()

    def case(self, n, inp, ans=None):
        (self.cases / f"{n}.in").write_text(inp)
        if ans is not None:
            (self.cases / f"{n}.ans").write_text(ans)

    def program(self, text):
        p = self.tmp / "sol.cp"
        p.write_text(text)
        return p

    def test_tokens_compare_numbers_with_a_point_within_1e_6(self):
        self.assertTrue(MOD.same_token(b"0.625", b"0.625000000"))
        self.assertTrue(MOD.same_token(b"1e3", b"1000.0000001"))
        self.assertFalse(MOD.same_token(b"10", b"10.5"))
        self.assertFalse(MOD.same_token(b"007", b"7"))
        self.assertIsNone(MOD.answer_diff(b"1  2\r\n3\n", b"1 2 3"))
        self.assertEqual(MOD.answer_diff(b"1 2", b"1 2 3"), "2 tokens, expected 3")

    def test_verdicts_on_answers(self):
        self.case("01", "2 3\n", "5\n")
        self.case("02", "2 2\n", "5\n")
        self.case("03", "0 0\n")
        got = MOD.run_cases(self.cpl, self.program("print(sum(map(int, input().split())))\n"), self.cases)
        self.assertEqual([(c["name"], c["verdict"]) for c in got], [("01", "ok"), ("02", "wrong-answer"), ("03", None)])
        self.assertIn("expected `5`, got `4`", got[1]["why"])

    def test_a_trap_is_a_runtime_error_and_a_refused_build_is_no_build(self):
        self.case("01", "1\n", "1\n")
        got = MOD.run_cases(self.cpl, self.program("raise SystemExit(3)\n"), self.cases)
        self.assertEqual(got[0]["verdict"], "runtime-error")
        refusing = script(self.tmp / "cpl2", "#!/bin/sh\nexit 1\n")
        self.assertEqual(MOD.run_cases(refusing, self.program(""), self.cases), "no-build")
        self.assertEqual(MOD.run_cases(self.cpl, self.program(""), self.tmp), "cpl-test-no-cases")

    def test_max_cases_can_be_left_out(self):
        self.case("01", "1\n", "1\n")
        self.case("02", "2\n", "1\n")
        (self.cases / "02.max").write_text("")
        got = MOD.run_cases(self.cpl, self.program("print(1)\n"), self.cases, max_cases=False)
        self.assertEqual([c["name"] for c in got], ["01"])

    def test_a_checker_judges_in_place_of_the_answer(self):
        self.case("01", "4\n", "2 2\n")
        checker = self.tmp / "check.py"
        checker.write_text("import sys\na, b = map(int, open(sys.argv[2]).read().split())\nsys.exit(a + b != 4)\n")
        got = MOD.run_cases(self.cpl, self.program("print(1, 3)\n"), self.cases, checker=checker)
        self.assertEqual(got[0]["verdict"], "ok")

    def test_an_interactor_talks_to_the_solution(self):
        self.case("01", "7\n")
        inter = self.tmp / "inter.py"
        inter.write_text("import sys\nx = open(sys.argv[1]).read().strip()\nprint('?', flush=True)\n"
                         "sys.exit(0 if input().strip() == x else 1)\n")
        good = MOD.run_cases(self.cpl, self.program("input()\nprint(7, flush=True)\n"), self.cases, interactor=inter)
        bad = MOD.run_cases(self.cpl, self.program("input()\nprint(8, flush=True)\n"), self.cases, interactor=inter)
        self.assertEqual((good[0]["verdict"], bad[0]["verdict"]), ("ok", "wrong-answer"))



class BoundsTest(unittest.TestCase):
    def test_a_strings_length_bound_is_its_len(self):
        self.assertEqual(MOD.read_ranges(["s"], "Str(len: 1..=3000)", {}), {"s.len": ("1", "3000")})
        self.assertEqual(MOD.read_ranges(["t"], 'Str(len: n..=n) of "01"', {}), {"t.len": ("n", "n")})

if __name__ == "__main__":
    unittest.main()


class MissingCommandTest(unittest.TestCase):
    """A mode whose cpl command is gone fails with one line naming it, not a subprocess error."""

    def setUp(self):
        tmp = Path(tempfile.mkdtemp())
        self.addCleanup(__import__("shutil").rmtree, tmp, True)
        self.cpl = script(tmp / "cpl", "#!/bin/sh\necho '{\"commands\": [{\"name\": \"check\"}, {\"name\": \"test\"}]}'\n")

    def test_a_mode_needing_build_names_it_and_p2_3(self):
        line = MOD.lacking(self.cpl, ["check", "size", "stress"])
        self.assertIn("`cpl build` for mode size", line)
        self.assertIn("`cpl build` for mode stress", line)
        self.assertIn("p2.3", line)
        self.assertIsNone(MOD.lacking(self.cpl, ["check", "tests"]))

    def test_dream_sizes_exits_before_building(self):
        with self.assertRaises(SystemExit) as e:
            MOD.dream_sizes_mode(SimpleNamespace(cpl=self.cpl, j=1, write=False))
        self.assertIn("`cpl build` for mode dream-sizes", str(e.exception.code))
        self.assertIn("p2.3", str(e.exception.code))
