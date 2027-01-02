"""Discovery, coverage and replay for cargo xtask tests. Run at the workspace root."""
import argparse
import csv
import itertools
import json
import os
import time
from pathlib import Path
import re
import shlex
import subprocess
import sys
import tempfile
import tomllib
import xml.etree.ElementTree as ET
from collections import defaultdict
from dataclasses import dataclass


@dataclass(frozen=True)
class Test:
    name: str
    path: str
    schedule: str
    command: str
    ms: int | None = None
    package: str = ""
    suite: str = ""


@dataclass(frozen=True)
class Selector:
    expr: str
    scope: list[str]


# Build the two expensive packages independently. Every other workspace
# member, including new crates, goes into the remaining archive.
SEPARATE = {"cpl-cases-bin": "harness", "cpl-driver": "driver"}
ARCHIVES = {
    **{name: ["-p", package] for package, name in SEPARATE.items()},
    "rest": ["--workspace", *itertools.chain.from_iterable(("--exclude", p) for p in SEPARATE)],
}


def archive_for(selector):
    packages = [selector.scope[i + 1] for i, arg in enumerate(selector.scope) if arg == "-p"]
    names = {SEPARATE.get(package, "rest") for package in packages}
    if len(names) > 1:
        raise ValueError(f"group spans multiple test archives: {packages}")
    return next(iter(names), "rest")


def selectors(registry):
    groups = registry["rust"]
    # Ignored tests are orthogonal to every ordinary nextest filter.
    explicit = [f"({v})" for k, v in groups.items() if k != "ignored"]
    remaining = "not (" + " or ".join(explicit) + ")"
    scopes = {
        **{name: ["-p", "cpl-cases-bin", "--test", "programs"] for name in ("cases", "smoke")},
        "editor": ["-p", "cpl-cases-bin", "--test", "diag_spans"],
        "ports": ["-p", "cpl-cases-bin", "--test", "corpus_ports"],
        "catalogue": ["-p", "cpl-cases-bin", "--test", "catalogue", "--test", "diag_rules"],
        "sessions": ["-p", "cpl-cases-bin", "--test", "editor_sweep", "--test", "diag_rules"],
        "recovery": ["-p", "cpl-cases-bin", "--test", "recovery_mutants"],
    }
    result = {name: Selector(expr, scopes.get(name, ["--workspace"])) for name, expr in groups.items()}
    workspace = ["--workspace"]
    owned = []
    for name, packages in {**registry["packages"], "harness": ["cpl-cases-bin"]}.items():
        scope = []
        for package in packages:
            scope.extend(["-p", package])
            workspace.extend(["--exclude", package])
        # Archives can contain several packages. Express the same boundaries
        # in the filterset that Cargo enforces at build time in a local run.
        package_filter = " or ".join(f"package(={p})" for p in packages)
        owned.append(package_filter)
        result[name] = Selector(f"({package_filter}) and {remaining}", scope)
    result["workspace"] = Selector(f"not ({' or '.join(owned)}) and {remaining}", workspace)
    return result


def filters(group, selector):
    ignored = "only" if group == "ignored" else "default"
    return ["-E", selector.expr, "--run-ignored", ignored]


def discover(*args):
    cmd = ["cargo", "nextest", "list", "--message-format", "json", *args]
    data = json.loads(subprocess.check_output(cmd))["rust-suites"]
    return {(binary, name): suite for binary, suite in data.items()
            for name, info in suite["testcases"].items()
            if info["filter-match"]["status"] == "matches"}


def archived(sources, names, *args):
    tests = {}
    for name in names:
        found = discover(*sources[name], *args)
        overlap = tests.keys() & found.keys()
        if overlap:
            sys.exit(f"tests in multiple archives: {overlap}")
        tests.update(found)
    return tests


def archive_sources(directory, tmp):
    """Extract each archive once. Reuse nextest's metadata across all hash partitions."""
    sources = {}
    for name in ARCHIVES:
        dest = Path(tmp) / name
        dest.mkdir()
        subprocess.run(["cargo", "nextest", "list", "--list-type", "binaries-only",
                        "--archive-file", directory / f"{name}.tar.zst", "--extract-to", dest,
                        "--workspace-remap", Path.cwd()],
                       stdout=subprocess.DEVNULL, check=True)
        target = dest / "target"
        sources[name] = ["--workspace-remap", Path.cwd(), "--target-dir-remap", target,
                         "--cargo-metadata", target / "nextest/cargo-metadata.json",
                         "--binaries-metadata", target / "nextest/binaries-metadata.json"]
    return sources


def partition(groups, parts=None, archives=None):
    """Check the exact selectors used for execution against independent workspace discovery."""
    expected = (archived(archives, ARCHIVES, "--run-ignored", "all") if archives
                else discover("--workspace", "--run-ignored", "all"))
    assigned = {}
    for group, selector in groups.items():
        count = (parts or {}).get(group, 1)
        for i in range(1, count + 1):
            args = filters(group, selector)
            if count > 1:
                args += ["--partition", f"hash:{i}/{count}"]
            if archives:
                # Nightly selectors search the entire workspace. Each main
                # job can only see the archive it actually downloads.
                names = ARCHIVES if group in ("nightly", "ignored") else [archive_for(selector)]
                selected = archived(archives, names, *args)
            else:
                selected = discover(*selector.scope, *args)
            if not selected:
                sys.exit(f"empty Rust selection: {group} {i}/{count}")
            for key in selected:
                if key in assigned:
                    sys.exit(f"{key} selected twice by {group} and {assigned[key]}")
                assigned[key] = group
    if expected.keys() != assigned.keys():
        sys.exit(f"test map disagrees with discovery: {expected.keys() ^ assigned.keys()}")
    return expected, assigned


def rerun(binary, name, ignored=False):
    expr = f"binary_id(={binary}) and test(={name})"
    cmd = ["cargo", "nextest", "run", "-p", binary.split("::")[0], "-E", expr]
    if ignored:
        cmd += ["--run-ignored", "only"]
    return shlex.join(cmd)


def rust_tests(found, owners=None):
    times = {}
    for report in Path("target/nextest").glob("*/junit.xml"):
        for test in ET.parse(report).iter("testcase"):
            if test.get("time"):
                times[test.get("classname"), test.get("name")] = round(float(test.get("time")) * 1000)
    # A function name alone can be ambiguous. Fall back to the test target
    # when macros or duplicate names prevent an unambiguous source location.
    sources = defaultdict(set)
    for cwd in {s["cwd"] for s in found.values()}:
        for subdir in ("src", "tests"):
            for path in (Path(cwd) / subdir).rglob("*.rs"):
                for name in re.findall(r"(?m)^\s*fn\s+(\w+)\s*\(", path.read_text()):
                    sources[cwd, name].add(path.relative_to(Path.cwd()).as_posix())
    for (binary, name), suite in sorted(found.items()):
        paths = sources[suite["cwd"], name.split("::")[-1]]
        path = next(iter(paths)) if len(paths) == 1 else str(Path(suite["cwd"]).relative_to(Path.cwd()))
        group = owners[binary, name] if owners is not None else ""
        if suite["testcases"][name]["ignored"]:
            group = "ignored"
        schedule = "nightly" if group in ("nightly", "ignored") else "main"
        yield Test(f"{binary}::{name}", path, schedule, rerun(binary, name, group == "ignored"),
                   ms=times.get((binary, name)), package=suite["package-name"], suite=group)


def case_paths():
    spec = Path("spec/conformance")
    for path in sorted(spec.rglob("*.cp")):
        yield path.relative_to(spec).as_posix(), path
    for path in sorted(Path("crates/cpl-driver/tests/programs").glob("*.cp")):
        yield "next/" + path.name, path


def check_editor(changed):
    ids = [ident for ident, path in case_paths() if str(path) in changed and path.is_file()]
    if not ids:
        print("No edited cases to replay in the editor.")
        return 0
    print("Checking editor and session agreement for", *ids, flush=True)
    return check_listed(ids, ["cargo", "test", "-p", "cpl-cases-bin", "--test", "diag_spans",
                              "every_case_holds_in_the_editor"])


def corpus_rows():
    with open("tests/corpus.tsv") as f:
        yield from csv.DictReader(f, delimiter="\t")


def check_rejected_ports(changed):
    paths = {row["case"] for row in corpus_rows() if row["verdict"] == "reject"}
    if not paths:
        sys.exit("No rejected ports found in tests/corpus.tsv")
    # A language change may require the same fix in the port and its sketch,
    # even when both previously passed. Include new programs before they have rows.
    names = ("port.cp", "dream.cp")
    for path in map(Path, changed):
        if path.parent.parent != Path("corpus/problems") or path.name not in names:
            continue
        for name in names:
            sibling = path.with_name(name)
            if sibling.is_file():
                paths.add(sibling.as_posix())
    print(f"Checking {len(paths)} corpus programs (rejections and edited problems)", flush=True)
    return check_listed(sorted(paths), ["cargo", "nextest", "run", "-p", "cpl-cases-bin", "--test", "corpus_ports"])


def check_listed(ids, command):
    env = os.environ.copy()
    env.pop("CPL_NEXT_ONLY", None)
    env.pop("CPL_NEXT_SHARD", None)
    with tempfile.TemporaryDirectory() as tmp:
        listing = Path(tmp).resolve() / "cases.txt"
        listing.write_text("".join(ident + "\n" for ident in ids))
        env["CPL_NEXT_CASES"] = str(listing)
        return subprocess.call(command, env=env)


def cases():
    with open("tests/case-ms.tsv") as f:
        times = {r["case"]: int(r["ms"]) for r in csv.DictReader(f, delimiter="\t")}
    for ident, path in case_paths():
        yield Test(ident, str(path), "main,conformance", "cargo xtask cases --cxx " + shlex.quote(ident),
                   times.get(ident), suite="cases.conformance")
    paths = {r["case"] for r in corpus_rows()}
    for path in sorted(paths):
        yield Test(path, path, "main", "cargo nextest run -p cpl-cases-bin --test corpus_ports",
                   suite="corpus.ports")


def non_rust_tests(registry):
    yield from cases()
    for suite in registry["suite"]:
        when = {"H": "hook", "F": "fast", "C": "main", "N": "nightly", "S": "site"}[suite["tier"]]
        yield Test(suite["id"], ", ".join(suite["files"]), when, suite.get("land", suite["cmd"]),
                   suite=suite["id"])


def edited_test_packages(changed):
    for path in map(Path, changed):
        if path.suffix != ".rs" or not path.is_file():
            continue
        if "tests" not in path.parts and "#[test]" not in path.read_text():
            continue
        for directory in path.parents:
            manifest = directory / "Cargo.toml"
            if manifest.is_file():
                package = tomllib.loads(manifest.read_text()).get("package")
                if package:
                    yield package["name"]
                break


def suggestion_inputs(registry, changed, query):
    yield from non_rust_tests(registry)
    # Only a search needs the full map. Otherwise discover individual
    # functions in edited test packages, even when other crates won't build.
    try:
        if query:
            yield from rust_tests(*partition(selectors(registry)))
            return
        for package in sorted(set(edited_test_packages(changed))):
            found = discover("-p", package, "--run-ignored", "all")
            yield from rust_tests(found)
    except subprocess.CalledProcessError:
        print("Rust discovery failed. Showing case, suite and package suggestions.", file=sys.stderr)


def changed_modules(changed):
    return {Path(p).stem for p in changed if re.fullmatch(r"std/\w+\.cp", p)}


MODEL_LIMIT = 6


def model_match(test, modules):
    if not modules or not test.name.startswith("std-models/"):
        return None
    imports = modules.intersection(re.findall(r"^use std\.(\w+)", Path(test.path).read_text(), re.M))
    # Prefer a module's own models, including prelude names that need no import.
    stem = Path(test.name).stem
    direct = {name for name in modules if stem == name or stem.startswith(name + "-")}
    if not direct and not imports:
        return None
    priority = (not direct, not (direct & imports), test.ms or 0, test.name)
    reason = "model imports " if imports else "model named for "
    return priority, reason + ", ".join("std." + m for m in sorted(imports or direct))


def fast_models(changed):
    modules = changed_modules(changed)
    ranked = []
    for test in cases():
        if test.path not in changed and (match := model_match(test, modules)):
            priority, _ = match
            ranked.append(priority)
    return [name for *_, name in sorted(ranked)[:MODEL_LIMIT]]


def suggest(tests, changed, affected, reached, query=""):
    edited = []
    models = []
    broader = []
    packages = {p for p in affected if query.lower() in p.lower()}
    modules = changed_modules(changed)
    edited_case = any(p.endswith(".cp") and p.startswith(("spec/conformance/", "crates/cpl-driver/tests/programs/"))
                      and Path(p).is_file() for p in changed)
    for test in tests:
        if test.suite == "corpus.ports" and test.path in changed and "corpus.rejections" in reached and not query:
            # The full corpus command takes over a minute. The reached
            # fast suite checks every edited pair in one invocation.
            continue
        if test.path in changed:
            edited.append((0, test.name, "edited " + test.path, test.command, test.ms))
        elif match := model_match(test, modules):
            priority, reason = match
            models.append((priority, (1, test.name, reason, test.command + " --check", test.ms)))
        elif test.suite and test.name in reached:
            if test.name == "cases.conformance" and not edited_case:
                # --changed selects case files only. Compiler and library edits
                # still need a runnable sample from the conformance suite.
                broader.append((2, test.name, "focused sample", "cargo xtask cases --focused --check", None))
            else:
                broader.append((2, test.name, "suite inputs changed", test.command, test.ms))
        elif test.package in affected:
            packages.add(test.package)
    # The fast profile excludes the case harness. Use its reached suites above.
    for package in packages - {"cpl-cases-bin"}:
        broader.append((3, package, "affected package", "cargo xtask test " + package, None))
    # A shared helper like std.rand reaches hundreds of models. Keep the
    # default list aligned with the hook, but allow searches across all hits.
    models.sort()
    if not query:
        models = models[:MODEL_LIMIT]
    return sorted(edited) + [row for _, row in models] + sorted(broader)


def audit(groups, parts, archives=None):
    _, owners = partition(groups, parts, archives)
    for name in groups:
        print(name, list(owners.values()).count(name))
    print(len(owners), "Rust tests assigned exactly once")
    main = {name.split("::")[-1] for (_, name), group in owners.items()
            if group not in ("nightly", "ignored")}
    checks = tomllib.loads(Path("plan/next/checks.toml").read_text())["check"]
    for check in checks:
        if check.get("built") and check["tier"] == "blocking" and "tests" in check:
            scope = main
            if check["run"] == "python3 scripts/test_map.py --ci cases":
                scope = {name for (_, name), group in owners.items() if group == "cases"}
            absent = {name.strip() for name in check["tests"].split(",")} - scope
            if absent:
                sys.exit(f"{check['id']} missing from main: {absent}")
    cases = dict(case_paths())
    missing = [r["case"] for r in corpus_rows() if not Path(r["case"]).is_file()]
    if missing:
        sys.exit(f"corpus rows with missing files: {missing[:10]}")
    with open("tests/status.tsv") as f:
        listed = {r["case"] for r in csv.DictReader(f, delimiter="\t")}
    if listed != cases.keys():
        sys.exit(f"case map disagrees with baseline: {listed ^ cases.keys()}")
    for sample in ("tests/focused.txt", "tests/cxx-smoke.txt"):
        ids = [s for s in Path(sample).read_text().splitlines() if s and not s.startswith("#")]
        if not ids or len(set(ids)) != len(ids) or set(ids) - cases.keys():
            sys.exit(f"empty, duplicated or missing cases in {sample}: {set(ids) - cases.keys()}")


def run_group(groups, group, part, archive=None):
    cmd = ["cargo", "nextest", "run", "--profile", "gate", "--no-fail-fast"]
    if archive:
        # The case runner locates cpl-harness at Cargo's compile-time path.
        # Restore the archive at the same path on this fresh runner.
        cmd += ["--archive-file", archive, "--extract-to", ".", "--extract-overwrite",
                "-E", groups[group].expr]
    else:
        cmd += [*groups[group].scope, *filters(group, groups[group])]
    if part:
        cmd += ["--partition", "hash:" + part]
    report = Path("target/nextest/gate/junit.xml")
    report.unlink(missing_ok=True)
    start = time.monotonic()
    env = os.environ.copy()
    if "CPL_NEXT_CASES" in env:
        env["CPL_NEXT_CASES"] = str(Path(env["CPL_NEXT_CASES"]).resolve(strict=True))
    code = subprocess.call(cmd, env=env)
    path = Path("target/results")
    path.mkdir(parents=True, exist_ok=True)
    failures = []
    if report.exists():
        for test in ET.parse(report).iter("testcase"):
            failed = test.find("failure")
            if failed is None:
                failed = test.find("error")
            if failed is None:
                continue
            binary, name = test.get("classname"), test.get("name")
            command = rerun(binary, name, group == "ignored")
            settings = [f"{k}={os.environ[k]}" for k in
                        ("CPL_NEXT_CASES", "CPL_NEXT_SHARD", "CPL_NEXT_CXX") if k in os.environ]
            if settings:
                command = shlex.join(["env", *settings, "cargo", "xtask", "tests", "--ci", group])
            detail = test.findtext("system-err") or test.findtext("system-out")
            print(f"{binary}::{name} failed. Rerun with {command}", file=sys.stderr)
            failures.append(dict(test=f"{binary}::{name}", expected="pass", kind="regression",
                                 actual=detail or failed.get("message") or failed.text or "failed",
                                 seconds=float(test.get("time", "0")), rerun=command))
    if code and not failures:
        failures.append(dict(test=group, expected="test results", actual=f"runner exit {code}",
                             kind="infrastructure", rerun=shlex.join(cmd)))
    sha = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    url = os.getenv("GITHUB_SERVER_URL", "https://github.com")
    run = os.getenv("GITHUB_RUN_ID")
    link = f"{url}/{os.getenv('GITHUB_REPOSITORY')}/actions/runs/{run}" if run else None
    result = dict(sha=sha, link=link, part=part, shard=os.getenv("CPL_NEXT_SHARD"),
                  cxx=bool(os.getenv("CPL_NEXT_CXX")), suite=group, failures=failures, seconds=time.monotonic()-start,
                  run=os.getenv("GITHUB_RUN_ID"), attempt=os.getenv("GITHUB_RUN_ATTEMPT"),
                  job=os.getenv("GITHUB_JOB"))
    (path / f"{group}.json").write_text(json.dumps(result, indent=2) + "\n")
    return code


def matrix(groups, parts, archive="all"):
    jobs = []
    for group in groups:
        if group in ("nightly", "ignored", "cases", "editor", "smoke"):
            continue
        owner = archive_for(groups[group])
        if archive != "all" and owner != archive:
            continue
        count = parts.get(group, 1)
        if count < 1:
            raise ValueError(f"no partitions for {group}")
        for index in range(1, count + 1):
            jobs.append({"group": group, "part": f"{index}/{count}", "archive": owner})
    return {"include": jobs}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--list", action="store_true")
    mode.add_argument("--suggest", action="store_true")
    mode.add_argument("--check-models", action="store_true")
    mode.add_argument("--check-editor", action="store_true")
    mode.add_argument("--check-rejected-ports", action="store_true")
    mode.add_argument("--audit", action="store_true")
    mode.add_argument("--ci")
    mode.add_argument("--matrix", nargs="?", const="all", choices=["all", *ARCHIVES])
    mode.add_argument("--build-archive", choices=ARCHIVES)
    parser.add_argument("--archive-dir", type=Path, help="audit the archives produced by CI")
    parser.add_argument("--part")
    parser.add_argument("--archive-file", help="reuse a nextest build on a fresh CI runner")
    parser.add_argument("--group", help="restrict --ci main to one matrix group")
    parser.add_argument("--reached", action="append", default=[], help=argparse.SUPPRESS)
    parser.add_argument("--changed", action="append", default=[], help=argparse.SUPPRESS)
    parser.add_argument("--affected", action="append", default=[], help=argparse.SUPPRESS)
    parser.add_argument("query", nargs="?", default="")
    args = parser.parse_args()
    if args.check_editor:
        sys.exit(check_editor(set(args.changed)))
    if args.check_rejected_ports:
        sys.exit(check_rejected_ports(args.changed))
    if args.check_models:
        models = fast_models(set(args.changed))
        if models:
            print("Checking", *models, flush=True)
            sys.exit(subprocess.call(["cargo", "xtask", "cases", "--check", *models]))
        print("No additional models match the edited modules.")
        return
    if args.archive_file and args.ci not in ("cases", "editor", "main"):
        parser.error("--archive-file requires --ci cases, editor or main")
    if args.archive_dir and not args.audit:
        parser.error("--archive-dir requires --audit")
    if args.build_archive:
        # The driver test binary builds 74s faster on four cores at opt-level 0.
        # Its slowest partition adds 28s. Keep editor and corpus runners optimized.
        config = []
        if args.build_archive == "driver":
            config = ["--config", "profile.test.package.cpl-driver.opt-level=0"]
        subprocess.run(["cargo", "nextest", "archive", *ARCHIVES[args.build_archive],
                        *config,
                        "--archive-file", f"{args.build_archive}.tar.zst", "--zstd-level", "1"], check=True)
        return
    registry = tomllib.loads(Path("tests/suites.toml").read_text())
    groups = selectors(registry)
    if args.matrix:
        print(json.dumps(matrix(groups, registry["partitions"], args.matrix)))
        return
    if args.audit:
        with tempfile.TemporaryDirectory() as tmp:
            sources = archive_sources(args.archive_dir, tmp) if args.archive_dir else None
            audit(groups, registry["partitions"], sources)
        return
    if args.ci:
        if args.ci == "main":
            selected = [g for g in groups if g not in ("nightly", "ignored")]
        elif args.ci in groups:
            selected = [args.ci]
        else:
            parser.error("unknown CI group")
        if args.group:
            if args.ci != "main" or args.group not in selected:
                parser.error("--group requires a main CI group")
            selected = [args.group]
        codes = [run_group(groups, g, args.part, args.archive_file) for g in selected]
        sys.exit(int(any(codes)))
    if args.suggest:
        entries = suggestion_inputs(registry, args.changed, args.query)
    else:
        entries = itertools.chain(rust_tests(*partition(groups)), non_rust_tests(registry))
    tests = (test for test in entries
             if args.query.lower() in f"{test.name} {test.path} {test.schedule} {test.suite}".lower())
    if args.suggest:
        rows = suggest(tests, set(args.changed), set(args.affected), set(args.reached), args.query)
        if not rows:
            print("No matching tests. Check repository rules with cargo xtask check.")
    else:
        rows = ((0, t.name, f"{t.schedule}\t{t.suite}\t{t.path}", t.command, t.ms) for t in tests)
    for _, name, reason, cmd, ms in rows:
        duration = "unknown" if ms is None else f"{ms / 1000:.1f}s"
        print(name, reason, duration, cmd, sep="\t")


if __name__ == "__main__":
    main()
