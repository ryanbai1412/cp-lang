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

    def test_a_sharded_run_is_read_whole_or_not_at_all(self):
        with tempfile.TemporaryDirectory() as t:
            t = Path(t)
            for i, case in ((1, "a.cp"), (2, "b.cp")):
                d = t / f"verdicts-{i}" / f"shard-{i}-of-3"
                d.mkdir(parents=True)
                (d / "passing.txt").write_text(case + "\n")
            self.assertEqual(compare.from_shards(t), {})
            d = t / "verdicts-3" / "shard-3-of-3"
            d.mkdir(parents=True)
            (d / "wrong.tsv").write_text("c.cp\twrong-reject\tcheck: E0201\n")
            self.assertEqual(compare.from_shards(t), {"a.cp": ("pass", ""), "b.cp": ("pass", ""),
                                                      "c.cp": ("wrong-reject", "check: E0201")})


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


class Published(unittest.TestCase):
    """A base's verdicts are published once and read back by the next lane."""

    def test_published_verdicts_merge_and_read_back_from_another_clone(self):
        import subprocess
        def git(cwd, *a):
            return subprocess.run(["git", *a], cwd=cwd, env=compare.GIT_ENV, check=True, capture_output=True,
                                  text=True).stdout.strip()
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            git(d, "init", "-q", "--bare", "origin.git")
            for lane in ("a", "b"):
                git(d, "clone", "-q", str(d / "origin.git"), lane)
                git(d / lane, "config", "user.name", "lane")
                git(d / lane, "config", "user.email", "lane@example.invalid")
            sha = "0" * 40
            self.assertEqual(compare.fetch_published(sha, d / "a.tsv", d / "a"), {})
            self.assertTrue(compare.publish(sha, {"x": ("pass", "")}, d / "a"))
            self.assertTrue(compare.publish(sha, {"y": ("refused", "check: E0602")}, d / "b"))
            got = compare.fetch_published(sha, d / "c.tsv", d / "a")
            self.assertEqual(got, {"x": ("pass", ""), "y": ("refused", "check: E0602")})
            self.assertTrue(compare.publish(sha, {"x": ("pass", "")}, d / "b"))

    def test_every_published_ancestor_is_offered_nearest_first(self):
        # A compare never waits on its base's run (coordinator 11-29 04:00): each published
        # ancestor answers the cases the commits since it can't reach.
        import subprocess
        def git(cwd, *a):
            return subprocess.run(["git", *a], cwd=cwd, env=compare.GIT_ENV, check=True, capture_output=True,
                                  text=True).stdout.strip()
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            git(d, "init", "-q", "--bare", "origin.git")
            git(d, "clone", "-q", str(d / "origin.git"), "a")
            a = d / "a"
            git(a, "config", "user.name", "lane")
            git(a, "config", "user.email", "lane@example.invalid")
            shas = []
            for n in range(4):
                git(a, "commit", "-q", "--allow-empty", "-m", f"c{n}")
                shas.append(git(a, "rev-parse", "HEAD"))
            git(a, "push", "-q", "origin", "HEAD:main")
            for s in (shas[0], shas[2], shas[3]):
                self.assertTrue(compare.publish(s, {"x": ("pass", "")}, a))
            self.assertEqual(compare.published_ancestors(shas[3], cwd=a), [shas[2], shas[0]])
            self.assertEqual(compare.published_ancestors(shas[1], cwd=a), [shas[0]])
            git(a, "fetch", "-q", "origin")
            # main's newest published tip, so a lane rebased onto it runs only its own side.
            self.assertEqual(compare.newest_published(cwd=a), shas[3])
            git(a, "commit", "-q", "--allow-empty", "-m", "c4")
            git(a, "push", "-q", "origin", "HEAD:main")
            git(a, "fetch", "-q", "origin")
            self.assertEqual(compare.newest_published(cwd=a), shas[3])

    def test_a_change_reaches_the_cases_that_can_see_it(self):
        with tempfile.TemporaryDirectory() as t:
            t = Path(t)
            files = {
                "std/core.cp": "use std.ops.{Eq}\n", "std/ops.cp": "", "std/b.cp": "",
                "std/a.cp": "use std.b.{Bee}\n", "std/c.cp": "",
                "std/prelude.cp": "use std.c.{\n    Cee,\n    Sea as Ocean,\n}\n",
                "spec/conformance/x/uses-a.cp": "use std.a.{Ay}\n", "spec/conformance/x/plain.cp": "ok\n",
                "spec/conformance/x/names-cee.cp": "let c = Cee()\n",
                "crates/cpl-next/tests/programs/n.cp": "let o = Ocean()\n",
            }
            for rel, text in files.items():
                (t / rel).parent.mkdir(parents=True, exist_ok=True)
                (t / rel).write_text(text)
            self.assertEqual(compare.reach(["std/b.cp"], t), {"x/uses-a.cp"})
            self.assertEqual(compare.reach(["std/c.cp"], t), {"x/names-cee.cp", "next/n.cp"})
            self.assertEqual(compare.reach(["handbook/x.md", "crates/cpl-next/tests/wrong.tsv"], t), set())
            self.assertEqual(compare.reach(["spec/conformance/x/plain.cp", "spec/conformance/x/gone.cp"], t),
                             {"x/plain.cp"})
            self.assertIsNone(compare.reach(["std/ops.cp"], t))
            self.assertIsNone(compare.reach(["std/prelude.cp"], t))
            self.assertIsNone(compare.reach(["crates/cpl-next-check/src/unify.rs"], t))
            self.assertIsNone(compare.reach(["Cargo.lock"], t))

    def test_scrub_cuts_the_checkouts_paths(self):
        got = compare.scrub({"x": ("refused", "check: /h/u/wt/spec/a.cp:3: E0602")}, Path("/h/u/wt"))
        self.assertEqual(got, {"x": ("refused", "check: spec/a.cp:3: E0602")})
