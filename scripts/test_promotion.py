"""Exercise report completeness, promotion and actual test scheduling."""
from datetime import datetime, timedelta, timezone
import json
from pathlib import Path
from subprocess import CalledProcessError
import sys
import tempfile
import tomllib
import unittest
from unittest.mock import patch
from contextlib import chdir

sys.path.insert(0, str(Path(__file__).resolve().parent))
import edge
from conformance import aggregate
from promotion import decision, latest
from test_map import ARCHIVES, archived, check_rejected_ports, fast_models, matrix, selectors, suggest, suggestion_inputs


class Coverage(unittest.TestCase):
    def test_port_or_sketch_edit_checks_the_pair_and_all_rejections(self):
        port = "corpus/problems/cf2115f1/port.cp"
        sketch = "corpus/problems/cf2115f1/dream.cp"
        rejected = "corpus/problems/other/dream.cp"
        rows = [{"case": rejected, "verdict": "reject"}, {"case": port, "verdict": "pass"}]
        with patch("test_map.corpus_rows", return_value=rows), patch("test_map.check_listed") as run:
            for changed in ([port], [sketch], [port, sketch]):
                check_rejected_ports(changed)
                self.assertEqual(run.call_args.args[0], sorted([rejected, port, sketch]))
            check_rejected_ports(["corpus/problems/cf2115f1/spec.cp"])
            self.assertEqual(run.call_args.args[0], [rejected])

    def test_edited_pair_suggests_one_focused_run(self):
        registry = tomllib.loads(Path("tests/suites.toml").read_text())
        changed = {"corpus/problems/cf2115f1/port.cp", "corpus/problems/cf2115f1/dream.cp"}
        tests = suggestion_inputs(registry, changed, "")
        rows = suggest(tests, changed, set(), {"corpus.rejections"})
        self.assertEqual([row[3] for row in rows], ["cargo xtask tests --check-rejected-ports"])

    def test_suggest_without_a_working_compiler(self):
        registry = tomllib.loads(Path("tests/suites.toml").read_text())
        with patch("test_map.discover", side_effect=CalledProcessError(1, "cargo")) as discover, \
                patch("sys.stderr"):
            for path in ["std/seq.cp", "crates/cpl-driver/src/tests/instances.rs"]:
                tests = suggestion_inputs(registry, [path], "")
                rows = suggest(tests, {path}, {"cpl-driver"}, {"cases.conformance"})
                self.assertEqual([r[3] for r in rows[-2:]],
                                 ["cargo xtask cases --focused --check", "cargo xtask test cpl-driver"])
            discover.assert_called_once_with("-p", "cpl-driver", "--run-ignored", "all")

    def test_library_edit_suggests_importing_models_and_preserves_edited_cases(self):
        registry = tomllib.loads(Path("tests/suites.toml").read_text())
        model = "std-models/math-sums.cp"
        changed = {"std/math.cp", "spec/conformance/std-models/math-prime.cp"}
        rows = suggest(suggestion_inputs(registry, changed, ""), changed, set(), {"cases.conformance"})
        self.assertEqual(rows[0][1], "std-models/math-prime.cp")
        self.assertEqual(sum(r[1] == rows[0][1] for r in rows), 1)
        self.assertIn((model, "model imports std.math", f"cargo xtask cases --cxx {model} --check"),
                      [r[1:4] for r in rows])
        self.assertEqual(rows[-1][3], "cargo xtask cases --changed")

    def test_automatic_models_cover_sieve_and_bound_shared_helper_fanout(self):
        self.assertIn("std-models/math-sums.cp", fast_models({"std/math.cp"}))
        rand = fast_models({"std/rand.cp"})
        self.assertEqual(len(rand), 6)
        self.assertIn("std-models/rand-uniform-gen.cp", rand)
        self.assertNotIn(rand[0], fast_models({"std/rand.cp", "spec/conformance/" + rand[0]}))

    def test_suggestions_follow_the_hook_but_search_can_find_more_models(self):
        registry = tomllib.loads(Path("tests/suites.toml").read_text())
        changed = {"std/rand.cp", "spec/conformance/std-models/rand-uniform-gen.cp"}
        tests = list(suggestion_inputs(registry, changed, ""))
        rows = suggest(tests, changed, set(), set())
        self.assertEqual(rows[0][1], "std-models/rand-uniform-gen.cp")
        self.assertEqual([r[1] for r in rows[1:]], fast_models(changed))
        self.assertGreater(len(suggest(tests, changed, set(), set(), "std-models")), len(rows))

    def test_every_group_is_scheduled_with_all_its_parts(self):
        registry = tomllib.loads(Path("tests/suites.toml").read_text())
        groups = selectors(registry)
        jobs = matrix(groups, registry["partitions"])["include"]
        self.assertEqual({j["group"] for j in jobs}, groups.keys() - {"cases", "editor", "smoke", "nightly", "ignored"})
        self.assertEqual({job["archive"] for job in jobs}, ARCHIVES.keys())
        for archive in ARCHIVES:
            selected = matrix(groups, registry["partitions"], archive)["include"]
            self.assertEqual(selected, [job for job in jobs if job["archive"] == archive])
        for job in jobs:
            group = job["group"]
            if group in ("ports", "recovery", "catalogue", "sessions", "harness"):
                self.assertEqual(job["archive"], "harness")
            elif group == "driver":
                self.assertEqual(job["archive"], "driver")
            else:
                self.assertEqual(job["archive"], "rest")
        for group, count in registry["partitions"].items():
            parts = [j["part"] for j in jobs if j["group"] == group]
            self.assertEqual(parts, [f"{i}/{count}" for i in range(1, count + 1)])

    def test_duplicate_archive_members_fail_discovery(self):
        sources = {"driver": ["driver"], "rest": ["rest"]}
        with patch("test_map.discover", return_value={("cpl-driver", "example"): {}}), \
                self.assertRaisesRegex(SystemExit, "multiple archives"):
            archived(sources, sources)


class Edge(unittest.TestCase):
    def test_late_build_never_displaces_a_newer_success(self):
        sha = "a" * 40
        late = dict(head_sha="b" * 40, run_number=20, id=123)
        newest = dict(head_sha=sha, run_number=21, id=124)
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp) / "output"
            with patch.dict(edge.os.environ, GITHUB_SHA=sha, GITHUB_OUTPUT=str(output)), \
                    patch.object(edge, "api", side_effect=[
                        {"workflow_runs": [late, newest]}, {"status": "identical"}
                    ]), patch.object(edge, "check", return_value=""):
                edge.select()
            self.assertEqual(output.read_text(), f"sha={sha}\nrun=124\n")

    def test_wait_for_compatible_workflows_before_creating_an_older_tag(self):
        candidate = dict(head_sha="a" * 40, run_number=12, id=123)
        with patch.dict(edge.os.environ, GITHUB_SHA="b" * 40), \
                patch.object(edge, "api", return_value={"workflow_runs": [candidate]}), \
                patch("subprocess.run"), patch("subprocess.check_output") as diff, \
                patch.object(edge, "check") as policy:
            diff.return_value = b".github/workflows/ci.yml\n"
            edge.select()
            self.assertIn(".github/workflows", diff.call_args.args[0])
            policy.assert_not_called()

    def test_workflow_change_during_download_or_upload_holds_publication(self):
        sha, tip = "a" * 40, "b" * 40
        for before, after, calls in [(tip, tip, 0), (sha, tip, 1), (sha, sha, 2)]:
            with self.subTest(before=before, after=after), \
                    patch.object(edge, "compiler_releases", return_value=[]), \
                    patch.object(edge, "api", side_effect=[{"sha": before}, {"sha": after}]), \
                    patch("subprocess.run"), patch("subprocess.check_output", return_value=b".github/workflows/ci.yml") as diff, \
                    patch.object(edge, "check", return_value=""), patch.object(edge, "gh") as gh:
                edge.promote(sha, [])
                self.assertEqual(gh.call_count, calls)
                if calls < 2:
                    self.assertIn(tip, diff.call_args.args[0])

    def test_all_tested_bytes_must_arrive_unchanged(self):
        sha = "a" * 40
        manifest = Path("Cargo.toml").read_bytes()
        with tempfile.TemporaryDirectory() as d, chdir(d):
            Path("Cargo.toml").write_bytes(manifest)
            binary = Path("cpl")
            binary.write_bytes(b"sample compiler")
            with patch.object(edge, "smoke") as smoke:
                for target in edge.TARGETS:
                    edge.package(target, sha, binary)
                    smoke.assert_called_with(edge.archive(target), edge.version(sha))
            paths = edge.manifest(sha)
            metadata = json.loads(Path("packages/latest.json").read_text())
            self.assertEqual(set(metadata["assets"]), edge.TARGETS.keys())
            for arch in ("x86_64", "aarch64"):
                self.assertIn(f"{arch}-unknown-linux-musl", metadata["assets"])
                self.assertIn(f"{arch}-apple-darwin", metadata["assets"])
            self.assertIn("x86_64-pc-windows-msvc", metadata["assets"])
            self.assertEqual(metadata["toolchain"], f"edge-{sha}")
            self.assertEqual(metadata["commit"], sha)
            with self.assertRaises(ValueError):
                edge.manifest("b" * 40)
            paths[0].write_bytes(b"other bytes")
            with self.assertRaises(ValueError):
                edge.manifest(sha)
            paths[0].unlink()
            with self.assertRaises(FileNotFoundError):
                edge.manifest(sha)

    def test_newer_release_after_the_first_page_prevents_rollback(self):
        old, new = "a" * 40, "b" * 40
        rows = [dict(isDraft=False, tagName=f"edge-{n:040x}", publishedAt="2026-12-29")
                for n in range(100)]
        rows.append(dict(isDraft=False, tagName=f"edge-{new}", publishedAt="2026-12-31"))
        rows.append(dict(isDraft=True, tagName=f"edge-{old}", publishedAt=None))
        rows.append(dict(isDraft=False, tagName="edge", publishedAt="2027-01-01"))
        with patch.dict(edge.os.environ, GITHUB_REPOSITORY="owner/repo"), \
                patch.object(edge, "api", return_value={"status": "behind"}) as api, \
                patch.object(edge, "gh", return_value="\n".join(map(json.dumps, rows))) as gh:
            edge.promote(old, [])
            api.assert_called_once_with(f"compare/{new}...{old}")
            self.assertEqual(gh.call_count, 1)
            self.assertIn("--paginate", gh.call_args.args)

    def test_retry_checks_the_draft_target_before_upload(self):
        sha = "a" * 40
        draft = dict(isDraft=True, tagName=f"edge-{sha}", databaseId=42)
        with patch.object(edge, "compiler_releases", return_value=[draft]), \
                patch.object(edge, "api", side_effect=[{"sha": sha}, {"target_commitish": "other"}]) as api, \
                patch.object(edge, "gh") as gh, self.assertRaisesRegex(ValueError, "different revision"):
            edge.promote(sha, [])
        api.assert_called_with("releases/42")
        gh.assert_not_called()

    def test_server_error_during_create_resumes_only_a_matching_draft(self):
        sha = "a" * 40
        tag = f"edge-{sha}"
        draft = dict(isDraft=True, tagName=tag, databaseId=42)
        current = dict(target_commitish=sha, tag_name=tag, draft=True)
        failure = CalledProcessError(1, "gh", stderr="HTTP 500 (releases)")
        with patch.object(edge, "compiler_releases", side_effect=[[], [draft]]), \
                patch.object(edge, "api", side_effect=[{"sha": sha}, {"sha": sha}, current, {"sha": sha}]), \
                patch.object(edge, "check", return_value="") as policy, patch("time.sleep"), \
                patch.object(edge, "gh", side_effect=[failure, "", "published"]) as gh:
            edge.promote(sha, ["archive", "index"])
        create, upload, publish = gh.call_args_list
        self.assertEqual(create.args[:3], ("release", "create", tag))
        self.assertEqual(upload.args, ("release", "upload", tag, "--clobber", "archive", "index"))
        policy.assert_called_once()
        self.assertEqual(publish.args[:3], ("release", "edit", tag))

    def test_draft_list_can_be_stale_before_upload(self):
        sha = "a" * 40
        tag = f"edge-{sha}"
        draft = dict(isDraft=True, tagName=tag, databaseId=42)
        for name, private in [(tag, False), ("different", True)]:
            current = dict(target_commitish=sha, tag_name=name, draft=private)
            with self.subTest(name=name, draft=private), \
                    patch.object(edge, "compiler_releases", return_value=[draft]), \
                    patch.object(edge, "api", side_effect=[{"sha": sha}, current]), \
                    patch.object(edge, "gh") as gh, self.assertRaisesRegex(ValueError, "changed"):
                edge.promote(sha, [])
            gh.assert_not_called()

    def test_lost_publish_response_never_overwrites_a_public_release(self):
        sha = "a" * 40
        live = dict(isDraft=False, tagName=f"edge-{sha}", publishedAt="2026-12-31")
        failure = CalledProcessError(1, "gh", stderr="HTTP 502")
        with patch.object(edge, "compiler_releases", side_effect=[[], [live]]), \
                patch.object(edge, "api", return_value={"sha": sha}), patch("time.sleep"), \
                patch.object(edge, "check", return_value=""), \
                patch.object(edge, "gh", side_effect=["", failure]) as gh:
            edge.promote(sha, [])
        self.assertEqual(gh.call_count, 2)

    def test_only_server_errors_retry_and_attempts_are_bounded(self):
        for status, attempts in [(403, 1), (422, 1), (503, 3)]:
            failure = CalledProcessError(1, "gh", stderr=f"HTTP {status}")
            with self.subTest(status=status), patch("time.sleep"), \
                    patch.object(edge, "compiler_releases", side_effect=failure) as releases, \
                    self.assertRaises(CalledProcessError):
                edge.promote("a" * 40, [])
            self.assertEqual(releases.call_count, attempts)

    def test_newly_red_result_cannot_publish(self):
        new = "b" * 40
        with patch.object(edge, "compiler_releases", return_value=[]), \
                patch.object(edge, "api", return_value={"sha": new}), patch.object(edge, "gh") as gh, \
                patch.object(edge, "check", return_value="101 distinct regressions"):
            with self.assertRaisesRegex(SystemExit, "101 distinct"):
                edge.promote(new, [])
            self.assertEqual(gh.call_count, 1)
            self.assertIn("--draft", gh.call_args.args)


class Promotion(unittest.TestCase):
    now = datetime.now(timezone.utc)

    def shard(self, root, index, count):
        path = root / f"status-{index-1}"
        path.mkdir()
        (path / "cases.json").write_text(json.dumps(dict(sha="tip", shard=f"{index}/2",
                                                         cxx=True, failures=[], run="1", attempt="1")))
        ids = [f"{index}-{i}" for i in range(count + 1)]
        (path / "times.tsv").write_text("".join(f"{case}\t10\n" for case in ids))
        (path / "status.tsv").write_text("case\tverdict\n" + "".join(f"{case}\tpass\n" for case in ids))
        (path / "changes.tsv").write_text(
            "case\tstage\tconfig\tkind\texpected\tactual\tnote\n"
            + "".join(f"{case}\trun\t{backend}\tregression\tpass\tsplit\tmismatch\n"
                      for case in ids[:-1] for backend in ("cpp", "engine"))
            + f"{ids[-1]}\tcheck\tnext\tdebt\tpass\treject\tknown\n"
            + f"{ids[-1]}\trun\tcpp\tunlisted\tno row\tpass\t\n")
        return set(ids)

    def test_count_only_regressed_cases_once(self):
        for count in (0, 100, 101):
            with self.subTest(count=count), tempfile.TemporaryDirectory() as d:
                root = Path(d)
                cases = self.shard(root, 1, count) | self.shard(root, 2, 0)
                report = aggregate(root, "tip", cases, 2)
                self.assertEqual(len(report["regressions"]), count)
                self.assertEqual(bool(decision(report, "tip", self.now, self.now)), count > 100)

    def test_counter_growth_can_tip_the_release_threshold(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            cases = self.shard(root, 1, 100) | self.shard(root, 2, 0)
            with (root / "status-0/changes.tsv").open("a") as changes:
                for case in ("1-0", "1-100"):
                    changes.write(f"{case}\tcounter\tinstances\tregression\t[22, 1, 22]\t[23, 1, 23]\tinsts, widest, fns\n")
            report = aggregate(root, "tip", cases, 2)
            self.assertEqual(len(report["regressions"]), 101)
            self.assertTrue(decision(report, "tip", self.now, self.now))

    def test_never_promote_from_partial_or_mixed_results(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            cases = self.shard(root, 1, 0)
            with self.assertRaises(FileNotFoundError):
                aggregate(root, "tip", cases, 2)
            cases |= self.shard(root, 2, 0)
            with self.assertRaises(ValueError):
                aggregate(root, "other", cases, 2)
            with self.assertRaises(ValueError):
                aggregate(root, "tip", cases | {"lost"}, 2)
            path = root / "status-1/cases.json"
            path.write_text(json.dumps(dict(json.loads(path.read_text()), attempt="2")))
            with self.assertRaises(ValueError):
                aggregate(root, "tip", cases, 2)
            path.write_text(json.dumps(dict(json.loads(path.read_text()), attempt="1",
                                           failures=[dict(kind="infrastructure")])))
            with self.assertRaisesRegex(ValueError, "runner failed"):
                aggregate(root, "tip", cases, 2)
            path.write_text(json.dumps(dict(json.loads(path.read_text()), failures=[])))
            (path.parent / "times.tsv").write_text("1-0\t10\n")
            with self.assertRaisesRegex(ValueError, "duplicate case"):
                aggregate(root, "tip", cases, 2)

    def test_new_complete_result_supersedes_red_even_if_older_run_finishes_last(self):
        def run(n):
            return dict(id=n, run_number=n, head_sha=str(n), created_at=self.now.isoformat(),
                        head_branch="main", event="push", conclusion="failure")

        def load(row):
            n = row["id"]
            if n < 3:
                return dict(sha=str(n), run=n, cases=120, regressions=list(range(102 - n)))

        report, started = latest([run(1), run(3), run(2)], load)
        self.assertEqual(report["sha"], "2")
        self.assertFalse(decision(report, "3", started, self.now))
        later = self.now + timedelta(hours=2)
        self.assertTrue(decision(report, "3", started, later))
        self.assertFalse(decision(report, "2", started, later))
        self.assertTrue(decision(None, "3", None, self.now))
