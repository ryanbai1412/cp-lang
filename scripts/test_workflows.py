"""Invariants for CI jobs, toolchain setup and publication."""
import glob
import os
import re
import shutil
import subprocess
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def uncapped_jobs(text):
    """Jobs under `jobs:` with neither `timeout-minutes:` nor a reusable `uses:`."""
    out, job, capped, in_jobs = [], None, False, False
    for line in text.split("\n") + ["end:"]:
        top = re.match(r"^\S", line)
        name = in_jobs and re.match(r"^  ([\w-]+):\s*(#.*)?$", line)
        if (top or name) and job and not capped:
            out.append(job)
        if top:
            job, in_jobs = None, line.startswith("jobs:")
        elif name:
            job, capped = name.group(1), False
        elif job and re.match(r"^    (timeout-minutes|uses):", line):
            capped = True
    return out


def job_block(text, job):
    m = re.search(rf"^  {re.escape(job)}:\s*\n((?:    .*\n|\s*\n)*)", text, re.M)
    return m.group(1) if m else ""



def gradle_jobs_without_rust(text):
    """Jobs that run the JetBrains Gradle build with no `setup-rust` step before it: the
    build runs cargo to write the plugin's generated Kotlin (decision 611)."""
    out = []
    for job in re.findall(r"^  ([\w-]+):\s*(?:#.*)?$", text.split("\njobs:", 1)[-1], re.M):
        block = job_block(text, job)
        gradle = block.find("jetbrains-gradle")
        if gradle >= 0 and "./.github/actions/setup-rust" not in block[:gradle]:
            out.append(job)
    return out


def fake_curl(body):
    """A `curl` that answers 200 with `body`, to stdout or to `-o FILE` with
    `-w '%{http_code}'` as scripts/retry.sh's fetch_optional asks."""
    return ('out=\nwhile [ $# -gt 0 ]; do case $1 in -o) out=$2; shift 2 ;; -w) shift 2 ;; *) shift ;; esac; done\n'
            f"if [ -n \"$out\" ]; then printf '%s\\n' '{body}' >\"$out\"; printf 200; else printf '%s\\n' '{body}'; fi")

class WorkflowTest(unittest.TestCase):
    def test_cpp_smoke_runs_once_on_the_cpp_runner(self):
        with open(os.path.join(ROOT, ".github/workflows/ci.yml"), encoding="utf-8") as f:
            workflow = f.read()
        command = "python3 scripts/test_map.py --ci main --group smoke --archive-file broad.tar.zst"
        self.assertEqual(workflow.count(command), 1)
        self.assertIn(command, job_block(workflow, "cxx"))

    def test_skipped_promotions_cannot_replace_a_waiting_run(self):
        for workflow, job, group in (
            ("publish", "publish", "publish-edge"),
            ("site", "select", "site-deploy"),
        ):
            with self.subTest(workflow=workflow):
                path = os.path.join(ROOT, ".github", "workflows", workflow + ".yml")
                with open(path, encoding="utf-8") as f:
                    text = f.read()
                condition = re.search(r"^    if: (.+)$", job_block(text, job), re.M)[1]
                self.assertIn("github.event.workflow_run.conclusion != 'cancelled'", condition)
                concurrency = text.split("\nconcurrency:\n", 1)[1].split("\njobs:", 1)[0]
                expression = " ".join(concurrency.split("group: >-", 1)[1].split())
                self.assertEqual(
                    expression,
                    "${{ " + condition + f" && '{group}' || github.run_id " + "}} cancel-in-progress: false",
                )

    def test_shared_test_cache_uses_the_same_cargo_environment(self):
        # Both rust-cache and sccache include CARGO_* in the key, even color.
        def cargo_env(name):
            path = os.path.join(ROOT, ".github", "workflows", name)
            with open(path, encoding="utf-8") as f:
                return dict(re.findall(r"^  (CARGO_\w+): (.+)$", f.read(), re.M))

        for name in ("nightly.yml", "conformance.yml"):
            self.assertEqual(cargo_env(name), cargo_env("ci.yml"), name)

    @unittest.skipUnless(shutil.which("actionlint") and shutil.which("shellcheck"),
                         "actionlint and shellcheck are not both installed")
    def test_actionlint_passes(self):
        run = subprocess.run(["actionlint"], cwd=ROOT, capture_output=True, text=True)
        self.assertEqual(run.returncode, 0, run.stdout + run.stderr)

    def test_every_jetbrains_gradle_job_sets_up_rust_first(self):
        for path in sorted(glob.glob(os.path.join(ROOT, ".github", "workflows", "*.yml"))):
            with open(path, encoding="utf-8") as f:
                self.assertEqual(gradle_jobs_without_rust(f.read()), [], os.path.basename(path))

    def test_a_gradle_job_without_rust_is_found(self):
        steps = "    runs-on: ubuntu-latest\n    steps:\n"
        gradle = "      - run: just jetbrains-gradle buildPlugin\n"
        rust = "      - uses: ./.github/actions/setup-rust\n"
        text = f"on: push\njobs:\n  bare:\n{steps}{gradle}  late:\n{steps}{gradle}{rust}  set:\n{steps}{rust}{gradle}  other:\n{steps}"
        self.assertEqual(gradle_jobs_without_rust(text), ["bare", "late"])

    def test_the_wasm_ratchet_compares_with_the_nearest_first_parent_that_saved_sizes(self):
        with tempfile.TemporaryDirectory() as d:
            repo, sizes, bin_dir = os.path.join(d, "r"), os.path.join(d, "sizes"), os.path.join(d, "bin")
            os.makedirs(sizes)
            os.makedirs(bin_dir)
            with open(os.path.join(bin_dir, "node"), "w", encoding="utf-8") as f:
                f.write(f'#!/usr/bin/env bash\necho "node $*" >>{d}/node.log\n')
            os.chmod(os.path.join(bin_dir, "node"), 0o755)
            run = lambda *a: subprocess.run(a, cwd=repo, capture_output=True, text=True, check=True).stdout.strip()
            os.makedirs(repo)
            run("git", "init", "-q")
            for i in range(3):
                run("git", "-c", "user.name=t", "-c", "user.email=t@example.com", "commit", "-q", "--allow-empty", "-m", str(i))
            saved = run("git", "rev-parse", "HEAD~2")
            with open(os.path.join(sizes, f"{saved}.json"), "w", encoding="utf-8") as f:
                f.write("{}")
            env = {**os.environ, "PATH": bin_dir + os.pathsep + os.environ["PATH"]}
            script = os.path.join(ROOT, "scripts", "wasm-ratchet.sh")
            out = subprocess.run(["bash", script, "check", "cpl.wasm", sizes], cwd=repo, env=env, capture_output=True, text=True)
            self.assertEqual(out.returncode, 0, out.stderr)
            self.assertIn("wasm-ratchet: against", out.stdout)
            with open(os.path.join(d, "node.log"), encoding="utf-8") as f:
                self.assertEqual(f.read(), f"node web/scripts/wasm-crates.mjs --data cpl.wasm --parent {sizes}/{saved}.json\n")
            os.remove(os.path.join(sizes, f"{saved}.json"))
            out = subprocess.run(["bash", script, "check", "cpl.wasm", sizes], cwd=repo, env=env, capture_output=True, text=True)
            self.assertEqual(out.returncode, 0, out.stderr)
            self.assertIn("::warning::wasm-ratchet: no saved sizes", out.stdout)

    def test_the_wasm_ratchet_on_main_pushes_the_budgets_it_lowers(self):
        with tempfile.TemporaryDirectory() as d:
            remote, repo, sizes, bin_dir = (os.path.join(d, n) for n in ("remote.git", "r", "sizes", "bin"))
            os.makedirs(sizes)
            os.makedirs(bin_dir)
            budgets = os.path.join("web", "scripts", "wasm-crate-budgets.json")
            for name, body in (
                ("node", f'echo "node $*" >>{d}/node.log\n'
                         f'[ "${{@: -1}}" != --lower-budgets ] || [ ! -e {d}/lower ] || echo \'{{"core": 62900}}\' >{budgets}'),
                ("gh", f'echo "gh $*" >>{d}/gh.log'),
            ):
                with open(os.path.join(bin_dir, name), "w", encoding="utf-8") as f:
                    f.write("#!/usr/bin/env bash\n" + body + "\n")
                os.chmod(os.path.join(bin_dir, name), 0o755)
            run = lambda *a, cwd=repo: subprocess.run(a, cwd=cwd, capture_output=True, text=True, check=True).stdout.strip()
            run("git", "init", "-q", "--bare", "-b", "main", remote, cwd=d)
            run("git", "clone", "-q", remote, repo, cwd=d)
            os.makedirs(os.path.join(repo, "web", "scripts"))
            with open(os.path.join(repo, budgets), "w", encoding="utf-8") as f:
                f.write('{"core": 71100}\n')
            run("git", "add", "-A")
            for i in range(2):
                run("git", "-c", "user.name=t", "-c", "user.email=t@example.com", "commit", "-q", "--allow-empty", "-m", str(i))
            run("git", "push", "-q", "origin", "HEAD:main")
            with open(os.path.join(sizes, run("git", "rev-parse", "HEAD~1") + ".json"), "w", encoding="utf-8") as f:
                f.write("{}")
            # As inside a git hook, whose identity must not end up on the bot's commit.
            env = {**os.environ, "PATH": bin_dir + os.pathsep + os.environ["PATH"],
                   "GIT_AUTHOR_NAME": "a hook's author", "GIT_COMMITTER_NAME": "a hook's committer"}
            script = os.path.join(ROOT, "scripts", "wasm-ratchet.sh")
            lower = lambda: subprocess.run(["bash", script, "lower", "cpl.wasm", sizes], cwd=repo, env=env, capture_output=True, text=True)
            out = lower()
            self.assertEqual(out.returncode, 0, out.stderr)
            self.assertEqual(run("git", "log", "-1", "--format=%s", "main", cwd=remote), "1", "nothing lowered, nothing pushed")
            self.assertFalse(os.path.exists(os.path.join(d, "gh.log")))
            open(os.path.join(d, "lower"), "w").close()
            tip = run("git", "rev-parse", "--short", "HEAD")
            out = lower()
            self.assertEqual(out.returncode, 0, out.stderr)
            self.assertEqual(run("git", "log", "-1", "--format=%s%n%an", "main", cwd=remote),
                             f"ci: lower wasm budgets to {tip}'s sizes\ngithub-actions[bot]")
            self.assertEqual(run("git", "show", f"main:{budgets}", cwd=remote), '{"core": 62900}')
            with open(os.path.join(d, "gh.log"), encoding="utf-8") as f:
                self.assertEqual(f.read(), "gh workflow run ci.yml --ref main\n")

    def test_site_selection_stops_at_runs_older_than_the_live_build(self):
        # The live commit's own run is usually cancelled, so it never matches
        # `$live`; without the time stop every listed run cost a `gh run view`
        # and the selection hit the API rate limit (ci/R25).
        with tempfile.TemporaryDirectory() as d:
            calls = os.path.join(d, "calls")
            for name, body in (
                ("curl", fake_curl('{"commit":"live","built":"2026-11-23T16:15:00Z"}')),
                ("gh", f'echo "$*" >>{calls}\n[ "$2" = list ] && printf "%s\\n" '
                       '"2 new 2026-11-23T17:00:00Z" "1 old 2026-11-23T16:00:00Z" "0 older 2026-11-23T15:00:00Z"\ntrue'),
            ):
                path = os.path.join(d, name)
                with open(path, "w", encoding="utf-8") as f:
                    f.write("#!/usr/bin/env bash\n" + body + "\n")
                os.chmod(path, 0o755)
            env = {**os.environ, "PATH": d + os.pathsep + os.environ["PATH"], "GITHUB_REPOSITORY": "o/r"}
            env.pop("GITHUB_OUTPUT", None)
            out = subprocess.run(["bash", os.path.join(ROOT, "scripts", "site-deployable.sh")],
                                 env=env, capture_output=True, text=True)
            self.assertEqual(out.returncode, 0, out.stderr)
            self.assertEqual(out.stdout, "")
            with open(calls, encoding="utf-8") as f:
                views = [l for l in f if l.startswith("api") and "/jobs" in l]
            self.assertEqual(len(views), 1, "only the run newer than the live build is inspected")

    def test_the_site_deploys_only_when_every_browser_part_passed(self):
        # The browser tests run as matrix parts; one failing part must hold
        # the deploy as the single job did.
        with tempfile.TemporaryDirectory() as d:
            for name, body in (
                ("curl", fake_curl('{"commit":"live","built":"2026-11-23T16:15:00Z"}')),
                ("gh", '''if [ "$2" = list ]; then
    echo "3 partial 2026-11-23T19:00:00Z"
    echo "2 new 2026-11-23T18:00:00Z"
    echo "1 old 2026-11-23T17:00:00Z"
fi
if [[ "$2" = */actions/runs/*/jobs* ]]; then
    echo "success site build"
    echo "success site browser tests (2)"
    echo "success site browser tests (1)"
    [[ "$2" = */runs/2/* ]] && echo "failure site browser tests (3)"
    [[ "$2" = */runs/1/* ]] && echo "success site browser tests (3)"
fi
[[ "$2" = */compare/*...live ]] && echo behind
true'''),
            ):
                path = os.path.join(d, name)
                with open(path, "w", encoding="utf-8") as f:
                    f.write("#!/usr/bin/env bash\n" + body + "\n")
                os.chmod(path, 0o755)
            env = {**os.environ, "PATH": d + os.pathsep + os.environ["PATH"], "GITHUB_REPOSITORY": "o/r"}
            env.pop("GITHUB_OUTPUT", None)
            out = subprocess.run(["bash", os.path.join(ROOT, "scripts", "site-deployable.sh")],
                                 env=env, capture_output=True, text=True)
            self.assertEqual((out.returncode, out.stdout), (0, "old\n"), out.stderr)

    def test_every_job_has_a_timeout(self):
        for path in sorted(glob.glob(os.path.join(ROOT, ".github", "workflows", "*.yml"))):
            with open(path, encoding="utf-8") as f:
                self.assertEqual(uncapped_jobs(f.read()), [],
                                 f"{os.path.relpath(path, ROOT)}: add timeout-minutes to these jobs")

    def test_no_ci_job_fails_without_turning_main_red(self):
        with open(os.path.join(ROOT, ".github", "workflows", "ci.yml"), encoding="utf-8") as f:
            self.assertNotIn("continue-on-error", f.read(),
                             "a red nobody sees is not a check: block, or report from the watchdog (ci/R29)")

    def test_every_workflow_sets_rust_up_through_one_action(self):
        wf = os.path.join(ROOT, ".github", "workflows")
        for name in sorted(os.listdir(wf)):
            with open(os.path.join(wf, name), encoding="utf-8") as f:
                text = f.read()
            for own in ("rustup toolchain install", "Swatinem/rust-cache", "scripts/ci-mtime.sh",
                        "dtolnay/rust-toolchain"):
                self.assertNotIn(own, text, f"{name}: use ./.github/actions/setup-rust (ci/R38)")
            self.assertNotIn("TARGET_KEY:", text, name)

    def test_every_job_that_runs_uv_sets_it_up(self):
        with open(os.path.join(ROOT, "justfile"), encoding="utf-8") as f:
            recipes = re.findall(r"^([\w-]+)[^\n]*:\n((?:[ \t]+.*\n?)*)", f.read(), re.M)
        via_uv = [n for n, body in recipes if re.search(r"\buv\b|scripts/check\.sh", body)]
        uses_uv = re.compile(r"^\s*(-\s*)?run:.*(\buv\b|scripts/check\.sh|\bjust (%s)(?![\w-]))" % "|".join(via_uv), re.M)
        for path in sorted(glob.glob(os.path.join(ROOT, ".github", "workflows", "*.yml"))):
            with open(path, encoding="utf-8") as f:
                text = f.read()
            jobs = re.findall(r"^  ([\w-]+):\s*(?:#.*)?$", text.split("\njobs:\n", 1)[-1], re.M)
            for job in jobs:
                block = job_block(text, job)
                if uses_uv.search(block):
                    self.assertIn("astral-sh/setup-uv", block,
                                  f"{os.path.relpath(path, ROOT)} job {job}: runs uv, just or check.sh without setup-uv")

    def test_finds_an_uncapped_job(self):
        text = "on: push\njobs:\n  a:\n    timeout-minutes: 5\n    steps: []\n  b:\n    runs-on: x\n    steps:\n      - timeout-minutes: 3\n"
        self.assertEqual(uncapped_jobs(text), ["b"])


if __name__ == "__main__":
    unittest.main()
