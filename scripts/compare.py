#!/usr/bin/env python3
"""What a change does to cpl-next's verdicts: each case run on main's tip and on this tree, the
cases whose verdict or detail differ in one TSV, each tagged with the lane owning the stage
that answers it.

    uv run python scripts/compare.py [--reach | --only PARTS|FILE] [--base SHA] [--out FILE]
    uv run python scripts/compare.py --publish-run DIR --base SHA   # verdicts.yml's last step

`--only` takes `CPL_NEXT_ONLY`'s comma-separated id parts or a file of case ids, one per
line; `--reach` runs the cases this tree's change can move (`reach`: a crate or core std change
is every case); without either every case runs. The base (default: this tree's merge base with origin/main)
is read from a cache by SHA ($CPL_COMPARE_CACHE, default ~/.cache/cpl-compare/<sha>/verdicts.tsv),
filled from the verdicts any lane published for that SHA (`refs/cpl-verdicts/<sha>` on origin),
else from that SHA's CI lists@ shards when its run kept them, else (only when
$CPL_COMPARE_WAIT is set: a compare never blocks on a base by default) by waiting that many
seconds for its verdicts.yml run to publish, else from the published ancestors, nearest first,
each for the cases the commits since it can't reach, else by running the cases the
cache lacks on a worktree at the base, built in one cached target dir. What a base run adds is
published back, so each main tip's cases run once across lanes, not once per lane. Diff rows:
id, kind (regressed/fixed/changed, new to the tree, or unrun on the base), owner, base verdict, tip verdict, tip detail,
base detail.
"""
import argparse
import os
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TEST = ["cargo", "test", "--release", "-q", "-p", "cpl-next", "--test", "programs",
        "every_case_is_where_the_lists_say", "--", "--exact"]
# The lane owning each cpl-next stage (coordinator 2026-11-28, tests/facade_agreement.rs's `lane`).
LANES = {"decls": "C", "syntax": "J", "check": "J", "own": "F", "lower": "H", "link": "D"}


# A hook's GIT_DIR or GIT_INDEX_FILE must not redirect a git run in another clone; the
# identity variables stay, so commit-tree still knows who it is.
GIT_PLACES = ("GIT_DIR", "GIT_INDEX_FILE", "GIT_WORK_TREE", "GIT_OBJECT_DIRECTORY", "GIT_COMMON_DIR",
              "GIT_ALTERNATE_OBJECT_DIRECTORIES", "GIT_PREFIX")
GIT_ENV = {k: v for k, v in os.environ.items() if k not in GIT_PLACES}


def git(*args: str, cwd: Path = ROOT) -> str:
    return subprocess.run(["git", *args], cwd=cwd, env=GIT_ENV, check=True, capture_output=True, text=True).stdout.strip()


def owner(detail: str) -> str:
    return LANES.get(detail.split(":", 1)[0].strip(), "E")


def read_run(found: Path) -> dict[str, tuple[str, str]]:
    """Each case's (verdict, detail) from one run's lists (`target/cpl-next[/only|/shard-i-of-n]`)."""
    def rows(name: str) -> list[list[str]]:
        p = found / name
        return [l.split("\t") for l in p.read_text().splitlines() if l.strip()] if p.is_file() else []
    out = {r[0]: ("refused", r[1] if len(r) > 1 else "") for r in rows("refused.tsv")}
    out |= {r[0]: ("masked", out.get(r[0], ("", ""))[1]) for r in rows("masked.txt")}
    out |= {r[0]: ("pass", "") for r in rows("passing.txt")}
    out |= {r[0]: ("too-deep", "") for r in rows("too-deep.txt")}
    out |= {r[0]: (r[1], r[2] if len(r) > 2 else "") for r in rows("wrong.tsv") if len(r) > 1}
    return out


def write_tsv(path: Path, verdicts: dict[str, tuple[str, str]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("".join(f"{i}\t{v}\t{d}\n" for i, (v, d) in sorted(verdicts.items())))


def read_tsv(path: Path) -> dict[str, tuple[str, str]]:
    if not path.is_file():
        return {}
    rows = [l.split("\t", 2) for l in path.read_text().splitlines() if l.strip()]
    return {r[0]: (r[1], r[2] if len(r) > 2 else "") for r in rows}


def run(tree: Path, target: Path, ids: list[str] | None, only: str | None) -> dict[str, tuple[str, str]]:
    """The programs test on `tree` over `ids` (all cases when both are None), its lists read back."""
    env = dict(os.environ, CARGO_TARGET_DIR=str(target), CPL_NEXT_KEEP="1")
    env.pop("CPL_NEXT_SHARD", None)
    with tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False) as f:
        f.write("".join(i + "\n" for i in ids or []))
    if ids is not None:
        # A base older than CPL_NEXT_CASES reads CPL_NEXT_ONLY's parts; an id is its own part.
        env["CPL_NEXT_CASES"] = f.name
        # One environment string holds at most 128 KiB (MAX_ARG_STRLEN); past that such a
        # base runs every case, which is slower, not wrong.
        if len(parts := ",".join(ids)) < 100_000:
            env["CPL_NEXT_ONLY"] = parts
    elif only:
        env["CPL_NEXT_ONLY"] = only
    found = tree / "target/cpl-next" / ("only" if ids is not None or only else "")
    # The run writes its lists into the tree's target/, whatever CARGO_TARGET_DIR is.
    for name in ("passing.txt", "wrong.tsv", "refused.tsv", "masked.txt", "too-deep.txt"):
        (found / name).unlink(missing_ok=True)
    # It fails when a case is not where the tree's lists say; that is what this compares, so
    # only a run that wrote no lists is an error.
    got = subprocess.run(TEST, cwd=tree, env=env, capture_output=True, text=True)
    os.unlink(f.name)
    verdicts = read_run(found)
    if not verdicts:
        sys.exit(f"compare: the programs test on {tree} wrote no lists:\n{got.stderr[-3000:]}")
    return verdicts


def from_ci(sha: str, into: Path) -> dict[str, tuple[str, str]]:
    """`sha`'s verdicts from its CI run's 16 lists@ shards, when a run kept all of them."""
    runs = subprocess.run(["gh", "run", "list", "--commit", sha, "--workflow", "ci.yml", "--json",
                           "databaseId", "-q", ".[].databaseId"], cwd=ROOT, capture_output=True, text=True)
    for run_id in runs.stdout.split():
        with tempfile.TemporaryDirectory() as d:
            subprocess.run(["gh", "run", "download", run_id, "--pattern", "next-lists-*", "--dir", d],
                           cwd=ROOT, capture_output=True)
            shards = sorted(Path(d).glob("next-lists-*/shard-*"))
            if shards and len(shards) == int(shards[0].name.rsplit("-", 1)[-1]):
                out: dict[str, tuple[str, str]] = {}
                for s in shards:
                    out |= read_run(s)
                write_tsv(into, out)
                return out
    return {}


def verdicts_ref(sha: str) -> str:
    return f"refs/cpl-verdicts/{sha}"


def fetch_published(sha: str, into: Path, cwd: Path = ROOT) -> dict[str, tuple[str, str]]:
    """The verdicts lanes have published for `sha`, written to `into`; {} when none are."""
    ref = verdicts_ref(sha)
    if subprocess.run(["git", "fetch", "-q", "origin", f"+{ref}:{ref}"], cwd=cwd, env=GIT_ENV, capture_output=True).returncode:
        return {}
    into.parent.mkdir(parents=True, exist_ok=True)
    into.write_text(git("show", f"{ref}:verdicts.tsv", cwd=cwd) + "\n")
    return read_tsv(into)


def publish(sha: str, verdicts: dict[str, tuple[str, str]], cwd: Path = ROOT) -> bool:
    """Push `verdicts` (merged with what is already published) as `sha`'s, so the next lane
    comparing against it runs none of them. A rejected push (another lane published first)
    is fetched, merged and retried; never forced."""
    ref = verdicts_ref(sha)
    for _ in range(3):
        with tempfile.TemporaryDirectory() as d:
            have = fetch_published(sha, Path(d) / "v.tsv", cwd)
            if have.keys() >= verdicts.keys():
                return True
            merged = Path(d) / "m.tsv"
            write_tsv(merged, verdicts | have)
            blob = git("hash-object", "-w", str(merged), cwd=cwd)
            tree = subprocess.run(["git", "mktree"], cwd=cwd, env=GIT_ENV, input=f"100644 blob {blob}\tverdicts.tsv\n",
                                  capture_output=True, text=True, check=True).stdout.strip()
            parent = ["-p", ref] if have else []
            commit = git("commit-tree", tree, *parent, "-m", f"cpl-next verdicts at {sha}", cwd=cwd)
            if not subprocess.run(["git", "push", "-q", "origin", f"{commit}:{ref}"], cwd=cwd, env=GIT_ENV,
                                  capture_output=True).returncode:
                git("update-ref", ref, commit, cwd=cwd)
                return True
    return False


def from_shards(found: Path) -> dict[str, tuple[str, str]]:
    """The verdicts of a whole sharded run: every `shard-i-of-n` dir under `found`, {} unless
    all n are there (a partial run would publish a base missing cases as if they were new)."""
    shards = sorted({p.name: p for p in found.rglob("shard-*-of-*") if p.is_dir()}.items())
    if not shards or len(shards) != int(shards[0][0].rsplit("-", 1)[-1]):
        return {}
    out: dict[str, tuple[str, str]] = {}
    for _, s in shards:
        out |= read_run(s)
    return out


def publishing(sha: str) -> bool:
    """Whether `sha`'s verdicts.yml run is queued or running, so its verdicts are on the way."""
    got = subprocess.run(["gh", "run", "list", "--commit", sha, "--workflow", "verdicts.yml", "--json",
                          "status", "-q", ".[].status"], cwd=ROOT, capture_output=True, text=True)
    return any(s in ("queued", "in_progress", "waiting", "pending") for s in got.stdout.split())


def wait_published(sha: str, into: Path, wait: float) -> dict[str, tuple[str, str]]:
    """`sha`'s verdicts once its verdicts.yml run publishes them, polled for up to `wait` s."""
    end = time.time() + wait
    while publishing(sha) and time.time() < end:
        print(f"compare: waiting for {sha[:9]}'s verdicts.yml run to publish its verdicts", file=sys.stderr)
        time.sleep(30)
        if got := fetch_published(sha, into):
            return got
    return fetch_published(sha, into)


def scrub(verdicts: dict[str, tuple[str, str]], *trees: Path) -> dict[str, tuple[str, str]]:
    """Details with the checkout's own paths cut, so they read the same from any tree and
    publish no home path."""
    def cut(d: str) -> str:
        for t in trees:
            d = d.replace(f"{t}/", "")
        return d
    return {i: (v, cut(d)) for i, (v, d) in verdicts.items()}


def base_tree(cache: Path, sha: str) -> Path:
    wt = cache / "worktree"
    if not (wt / ".git").exists():
        git("worktree", "add", "-q", "--detach", str(wt), sha)
    else:
        git("checkout", "-q", "--detach", sha, cwd=wt)
    return wt


def case_ids_at(sha: str) -> set[str]:
    files = git("ls-tree", "-r", "--name-only", sha, "spec/conformance", "crates/cpl-next/tests/programs").split("\n")
    out = {f.removeprefix("spec/conformance/") for f in files if f.startswith("spec/conformance/") and f.endswith(".cp")}
    return out | {"next/" + f.rsplit("/", 1)[-1] for f in files
                  if f.startswith("crates/cpl-next/tests/programs/") and f.endswith(".cp")}


# Paths no programs verdict reads: prose, the factory, and the lists a run is judged against.
QUIET = re.compile(r"(\.md$|^(plan|handbook|research|scripts|\.github|editors|site)/"
                   r"|^crates/cpl-next/tests/(passing\.txt|wrong\.tsv|refused\.tsv|masked\.txt"
                   r"|too-deep\.txt|error-typed\.txt|facade-disagreements\.tsv|std-[a-z]+\.tsv)$)")
STD_NAME = re.compile(r"\bstd\.([a-z_0-9]+)")
USE = re.compile(r"^[ \t]*(?:pub[ \t]+)?use[ \t]+std\.([a-z_0-9]+)(?:\.\{([^}]*)\})?", re.M)


def case_files(tree: Path) -> dict[str, Path]:
    """Each case id at `tree` and its file (ids as `case_ids_at` names them)."""
    conf = tree / "spec/conformance"
    out = {str(p.relative_to(conf)): p for p in conf.rglob("*.cp")}
    return out | {"next/" + p.name: p for p in (tree / "crates/cpl-next/tests/programs").rglob("*.cp")}


def reach(changed: list[str], tree: Path) -> set[str] | None:
    """The case ids at `tree` that a change to `changed` paths can move; None when that is every
    case (a crate, the core std every program loads, or a path this doesn't know). A std module
    reaches a case that uses it or a module using it, or that names what the prelude brings from one."""
    cases = case_files(tree)
    out: set[str] = set()
    std_changed: set[str] = set()
    for rel in changed:
        if QUIET.search(rel):
            continue
        if rel.startswith("spec/conformance/") or rel.startswith("crates/cpl-next/tests/programs/"):
            stem = rel.rsplit("/", 1)[-1].split(".", 1)[0]
            hit = {i for i, p in cases.items() if p.name.split(".", 1)[0] == stem
                   and str(p.relative_to(tree)).rsplit("/", 1)[0] == rel.rsplit("/", 1)[0]}
            if not hit and rel.endswith(".cp"):
                continue  # a deleted case: no tree verdict to move
            if not hit:
                return None
            out |= hit
        elif re.fullmatch(r"std/[a-z_0-9]+\.cp", rel):
            std_changed.add(rel[4:-3])
        else:
            return None
    if not std_changed:
        return out
    uses: dict[str, set[str]] = {}
    # The prelude is no module a program loads whole: what it brings is matched by name below.
    for p in (tree / "std").glob("*.cp"):
        if p.stem != "prelude":
            uses[p.stem] = {m.group(1) for m in USE.finditer(p.read_text())}
    users = set(std_changed)  # every module whose closure holds a changed one
    while grown := {m for m, us in uses.items() if m not in users and us & users}:
        users |= grown
    core = {"core"}
    while grown := set().union(*(uses.get(m, set()) for m in core)) - core:
        core |= grown
    if "prelude" in std_changed or users & core:
        return None
    prelude = (tree / "std/prelude.cp").read_text() if (tree / "std/prelude.cp").exists() else ""
    names = {n.strip().split(" as ")[-1].strip() for m in USE.finditer(prelude) if m.group(1) in users
             for n in (m.group(2) or "").split(",") if n.strip()}
    word = re.compile(r"\b(" + "|".join(map(re.escape, sorted(names))) + r")\b") if names else None
    for i, p in cases.items():
        text = p.read_text()
        if set(STD_NAME.findall(text)) & users or (word and word.search(text)):
            out.add(i)
    return out


def changed_since(base: str, cwd: Path = ROOT) -> list[str]:
    """The paths this tree changes from `base`: committed, staged, unstaged and untracked."""
    return sorted(set(git("diff", "--name-only", base, cwd=cwd).split("\n")
                      + git("ls-files", "--others", "--exclude-standard", cwd=cwd).split("\n")) - {""})


def published_ancestors(sha: str, depth: int = 50, cwd: Path = ROOT) -> list[str]:
    """`sha`'s first-parent ancestors (itself excluded) with published verdicts, nearest first:
    a lane's reach run publishes only the cases it ran, so a nearer ref may lack what a farther
    one holds."""
    refs = git("ls-remote", "origin", "refs/cpl-verdicts/*", cwd=cwd).split("\n")
    published = {r.rsplit("/", 1)[-1] for r in refs if r}
    return [a for a in git("rev-list", "--first-parent", f"-n{depth}", sha, cwd=cwd).split()[1:]
            if a in published]


def newest_published(cwd: Path = ROOT, depth: int = 50) -> str | None:
    """origin/main's nearest first-parent commit (itself included) with published verdicts: a
    lane based on it runs only its own side (coordinator 08:39 11-29)."""
    refs = git("ls-remote", "origin", "refs/cpl-verdicts/*", cwd=cwd).split("\n")
    published = {r.rsplit("/", 1)[-1] for r in refs if r}
    return next((a for a in git("rev-list", "--first-parent", f"-n{depth}", "origin/main", cwd=cwd).split()
                 if a in published), None)


def diff(base: dict[str, tuple[str, str]], tip: dict[str, tuple[str, str]], at_base: set[str]) -> list[list[str]]:
    rows = []
    for i in sorted(tip):
        b, t = base.get(i), tip[i]
        if b is None:
            kind = "new" if i not in at_base else "unrun"
            b = ("", "")
        elif b == t:
            continue
        elif b[0] == "pass":
            kind = "regressed"
        elif t[0] == "pass":
            kind = "fixed"
        else:
            kind = "changed"
        rows.append([i, kind, owner(t[1] if t[0] != "pass" else b[1]), b[0], t[0], t[1], b[1]])
    return rows


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--only", help="CPL_NEXT_ONLY parts, or a file of case ids")
    ap.add_argument("--base", help="the main SHA to compare against (default: merge base with origin/main); "
                                   "`published`: main's newest tip with published verdicts, which HEAD must contain")
    ap.add_argument("--reach", action="store_true",
                    help="run only the cases this tree's change from the base can move (see `reach`)")
    ap.add_argument("--out", type=Path, help="the diff TSV (default target/compare/<base>.tsv)")
    ap.add_argument("--publish-run", type=Path, metavar="DIR",
                    help="publish the shard-i-of-n lists under DIR as --base's verdicts, and stop")
    a = ap.parse_args()
    t0 = time.time()
    if a.base == "published":
        got = newest_published()
        if not got:
            sys.exit("compare: no commit of origin/main's last 50 has published verdicts")
        if subprocess.run(["git", "merge-base", "--is-ancestor", got, "HEAD"], cwd=ROOT, env=GIT_ENV).returncode:
            sys.exit(f"compare: rebase onto {got[:9]}, main's newest tip with published verdicts, so the "
                     f"compare runs only this tree's side")
        a.base = got
    base = git("rev-parse", a.base or git("merge-base", "origin/main", "HEAD"))
    if a.publish_run:
        got = from_shards(a.publish_run)
        if not got:
            sys.exit(f"compare: {a.publish_run} doesn't hold every shard of one run")
        if not publish(base, got):
            sys.exit(f"compare: could not publish {verdicts_ref(base)}")
        print(f"compare: published {len(got)} verdicts as {verdicts_ref(base)}")
        return 0
    cache = Path(os.environ.get("CPL_COMPARE_CACHE") or Path.home() / ".cache/cpl-compare")
    ids = None
    if a.only and Path(a.only).is_file():
        ids = [l.strip() for l in Path(a.only).read_text().splitlines() if l.strip()]

    if a.reach and ids is None and not a.only:
        moved = reach(changed_since(base), ROOT)
        if moved is not None and not moved:
            print(f"compare: nothing this tree changes from {base[:9]} reaches a case")
            return 0
        ids = None if moved is None else sorted(moved)

    print(f"compare: running this tree ({'all cases' if ids is None and not a.only else a.only or f'{len(ids)} cases'})", file=sys.stderr)
    tip = run(ROOT, ROOT / "target", ids, None if ids is not None else a.only)

    at_base = case_ids_at(base)
    cached_path = cache / base / "verdicts.tsv"
    have = read_tsv(cached_path)
    if not have.keys() >= {i for i in tip if i in at_base}:
        have |= (fetch_published(base, cached_path) or from_ci(base, cached_path)
                 or wait_published(base, cached_path, float(os.environ.get("CPL_COMPARE_WAIT", "0"))))
    lacking = sorted(i for i in tip if i in at_base and i not in have)
    for anc in published_ancestors(base) if lacking else []:
        # What anc..base can't reach keeps anc's verdict; only the rest runs on the base.
        moved = reach([p for p in git("diff", "--name-only", anc, base).split("\n") if p],
                      base_tree(cache, base))
        if moved is None:
            break
        old = fetch_published(anc, cache / anc / "verdicts.tsv")
        took = {i: old[i] for i in lacking if i not in moved and i in old}
        have |= took
        if took:
            print(f"compare: {anc[:9]}'s published verdicts stand for {len(took)} cases "
                  f"{anc[:9]}..{base[:9]} can't reach", file=sys.stderr)
        lacking = sorted(i for i in tip if i in at_base and i not in have)
        if not lacking:
            break
    if lacking:
        if (pub := newest_published()) and pub != base:
            print(f"compare: {base[:9]} has no published verdicts for {len(lacking)} cases; a lane rebased "
                  f"onto {pub[:9]} (`--base published`) runs none of them", file=sys.stderr)
        print(f"compare: running {len(lacking)} cases on base {base[:9]} (cached in {cached_path})", file=sys.stderr)
        wt = base_tree(cache, base)
        ran = scrub(run(wt, cache / "target", lacking, None), wt, Path.home())
        have |= {i: v for i, v in ran.items() if i in set(lacking)}
        write_tsv(cached_path, have)
        if not publish(base, have):
            print(f"compare: could not publish {verdicts_ref(base)}; the next lane reruns these", file=sys.stderr)
    tip = scrub(tip, ROOT, Path.home())

    rows = diff(have, tip, at_base)
    out = a.out or ROOT / "target/compare" / f"{base[:12]}.tsv"
    out.parent.mkdir(parents=True, exist_ok=True)
    head = ["id", "kind", "owner", "base", "tip", "tip detail", "base detail"]
    out.write_text("".join("\t".join(r) + "\n" for r in [head, *rows]))
    kinds: dict[str, int] = {}
    for r in rows:
        kinds[r[1]] = kinds.get(r[1], 0) + 1
    print(f"compare: {len(tip)} cases against {base[:9]} in {time.time() - t0:.0f} s: "
          + (", ".join(f"{n} {k}" for k, n in sorted(kinds.items())) or "no difference") + f"; {out}")
    for r in rows:
        if r[1] == "regressed" or r[4] == "wrong-accept":
            print(f"  {r[1]} {r[0]} [{r[2]}] {r[4]}: {r[5][:160]}")
    return 1 if any(r[1] == "regressed" for r in rows) else 0


if __name__ == "__main__":
    sys.exit(main())
