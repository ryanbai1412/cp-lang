"""One command per task (ci/R36): every `just <recipe>` a live doc names
exists, every recipe says what it does in `just --list`, and every command in
infra's "Suites and tools" table (the contributor workflow) runs: a
`cargo xtask` command its usage lists, a script a recipe runs, or a file.
Every `scripts/...` path, `xtask X` and `cpl X` a live doc names exists too: a
file, a command xtask's usage lists, or a `cpl` command cpl-cli builds
(crates/cpl-cli/src/help.rs) or the CLI spec designs (spec/tools/cli.md's
command table). doc-commands-owed.txt lists the dead names not yet fixed; it
only shrinks."""
import glob
import os
import re
import shutil
import subprocess
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
HISTORY = ("research/", "corpus/", "plan/archive/")


def is_history(rel, text):
    """Records of what was true then: research, the corpus, worklogs, and notes folded
    into the handbook. They name the commands of their day, so they aren't checked."""
    return (rel.startswith(HISTORY) or os.path.basename(rel) == "worklog.md"
            or re.search(r"(?m)\A# .*\n+> Folded into ", text) is not None)


def recipes(justfile):
    """{name: (has_doc_comment, body)} for each recipe in a justfile."""
    out, lines = {}, justfile.split("\n")
    for i, line in enumerate(lines):
        if m := re.match(r"([a-z][\w-]*)(?:\s[^:=]*)?:(?!=)", line):
            body = []
            for b in lines[i + 1:]:
                if not b.startswith((" ", "\t")):
                    break
                body.append(b.strip())
            # just reads the comment above a recipe's attributes as its doc.
            j = i - 1
            while j >= 0 and lines[j].startswith("["):
                j -= 1
            out[m.group(1)] = (j >= 0 and lines[j].startswith("#"), "\n".join(body))
    return out


def unknown_recipes(docs, names):
    return sorted({f"{path}: just {r}" for path, text in docs
                   for r in re.findall(r"`just ([a-z][\w-]*)", text) if r not in names})


def table_commands(text):
    """Each row's command in the "Suites and tools" table: its first code span."""
    out = []
    for part in re.split(r"(?m)^## ", text)[1:]:
        if part.startswith("Suites and tools"):
            out += re.findall(r"(?m)^\| `([^`]+)`", part)
    return out


def xtask_commands(main_rs):
    """The commands `cargo xtask`'s usage lists (xtask/src/main.rs `USAGE`)."""
    usage = re.search(r'const USAGE: &str = "(.*?)";', main_rs, re.S)
    return set(re.findall(r"(?m)^  ([a-z][\w-]*)", usage.group(1))) if usage else set()


def tasks_without_command(commands, rs, xtask, exists=lambda path: True):
    bodies = "\n".join(b for _, b in rs.values()).replace("test_*", "test_")
    out = []
    for c in commands:
        if m := re.match(r"cargo xtask ([\w-]+)", c):
            ok = m.group(1) in xtask
        elif m := re.search(r"(scripts/[\w./*-]+)", c):
            ok = m.group(1).replace("test_*", "test_") in bodies
        else:
            ok = exists(c.split()[0])
        if not ok:
            out.append(c)
    return out


def cpl_commands(help_rs, cli_md):
    """The `cpl` commands cpl-cli builds (help.rs `name:`) and the ones spec/tools/cli.md's
    command table designs, read from source so the hook runs no binary."""
    built = set(re.findall(r'(?m)^\s*name: "([a-z][\w-]*)"', help_rs))
    return built | set(re.findall(r"(?m)^\| `cpl ([a-z][\w-]*)", cli_md))


SCRIPT_REF = re.compile(r"(?<![\w/.-])scripts/[\w./*-]*[\w*]")
XTASK_REF = re.compile(r"(?:cargo xtask|`xtask) ([a-z][\w-]*)")
CPL_REF = re.compile(r"(?:`|^[ \t]*(?:\$ )?)cpl ([a-z][\w-]*)", re.M)


def dead_commands(docs, xtask, cpl, exists):
    """(doc, name) for each scripts/ path that isn't a file, xtask command its usage
    doesn't list, and cpl command neither built nor designed, once per doc."""
    out = set()
    for rel, text in docs:
        out |= {(rel, m.group(0)) for m in SCRIPT_REF.finditer(text) if not exists(m.group(0))}
        out |= {(rel, "xtask " + m.group(1)) for m in XTASK_REF.finditer(text) if m.group(1) not in xtask}
        out |= {(rel, "cpl " + m.group(1)) for m in CPL_REF.finditer(text) if m.group(1) not in cpl}
    return out


def live_docs():
    """(path, text) of each tracked Markdown file that isn't history."""
    out = []
    files = subprocess.run(["git", "ls-files", "*.md"], cwd=ROOT, capture_output=True, text=True).stdout.split()
    for rel in files:
        if rel in ("decisions.md", "CHANGELOG.md"):
            continue
        with open(os.path.join(ROOT, rel), encoding="utf-8", errors="replace") as f:
            text = f.read()
        if not is_history(rel, text):
            out.append((rel, text))
    return out


def read(rel):
    with open(os.path.join(ROOT, rel), encoding="utf-8") as f:
        return f.read()


OWED = os.path.join(ROOT, "scripts", "doc-commands-owed.txt")


class DocCommandsTest(unittest.TestCase):
    def test_docs_name_only_commands_that_exist(self):
        found = dead_commands(live_docs(), xtask_commands(read("xtask/src/main.rs")),
                              cpl_commands(read("crates/cpl-cli/src/help.rs"), read("spec/tools/cli.md")),
                              lambda path: bool(glob.glob(os.path.join(ROOT, path))))
        with open(OWED, encoding="utf-8") as f:
            owed = {tuple(line.split("\t")) for line in f.read().splitlines() if line and not line.startswith("#")}
        self.assertEqual(sorted(found - owed), [],
                         "name the current command, or say **missing** where nothing replaces it (ci/R36)")
        self.assertEqual(sorted(owed - found), [], "fixed: drop these lines from scripts/doc-commands-owed.txt")

    def test_flags_dead_paths_and_commands(self):
        docs = [("a.md", "Run `scripts/gone.py`, then `cargo xtask check`, `xtask nope`,\n"
                         "`cpl run d.cp`, `cpl frob`; see `crates/x/scripts/y`.\n```\n$ cpl zap\ncpl test d\n```\n")]
        self.assertEqual(dead_commands(docs, {"check"}, {"run", "test"}, lambda p: False),
                         {("a.md", "scripts/gone.py"), ("a.md", "xtask nope"), ("a.md", "cpl frob"), ("a.md", "cpl zap")})

    def test_reads_cpl_commands_from_source(self):
        help_rs = 'const C: &[H] = &[\n    H {\n        name: "check",\n    },\n];\n'
        self.assertEqual(cpl_commands(help_rs, "| `cpl test d` | runs |\nsee `cpl other`\n"), {"check", "test"})


class JustfileTest(unittest.TestCase):
    def setUp(self):
        with open(os.path.join(ROOT, "justfile"), encoding="utf-8") as f:
            self.recipes = recipes(f.read())

    def test_docs_name_only_existing_recipes(self):
        docs = []
        for p in glob.glob(os.path.join(ROOT, "**", "*.md"), recursive=True):
            rel = os.path.relpath(p, ROOT)
            if rel.startswith(("node_modules", "target")) or "/node_modules/" in rel:
                continue
            with open(p, encoding="utf-8", errors="replace") as f:
                text = f.read()
            if not is_history(rel, text):
                docs.append((rel, text))
        self.assertEqual(unknown_recipes(docs, self.recipes), [], "add the recipe to justfile or fix the doc (ci/R36)")

    @unittest.skipUnless(shutil.which("just"), "just is not installed")
    def test_just_parses_the_justfile(self):
        # A comment that swallows the recipe line under it still reads as a recipe to
        # recipes() but breaks every `just` call (0b6150bd8).
        run = subprocess.run(["just", "--summary"], cwd=ROOT, capture_output=True, text=True)
        self.assertEqual(run.returncode, 0, run.stderr)

    def test_every_recipe_says_what_it_does(self):
        self.assertEqual([n for n, (doc, _) in self.recipes.items() if not doc and n != "default"], [],
                         "put a `# ...` comment above each recipe so `just --list` explains it (ci/R36)")

    def test_every_handbook_task_has_a_command(self):
        with open(os.path.join(ROOT, "handbook", "domains", "infra.md"), encoding="utf-8") as f:
            commands = table_commands(f.read())
        with open(os.path.join(ROOT, "xtask", "src", "main.rs"), encoding="utf-8") as f:
            xtask = xtask_commands(f.read())
        self.assertGreater(len(commands), 5)
        self.assertGreater(len(xtask), 5)
        self.assertEqual(tasks_without_command(commands, self.recipes, xtask,
                                               lambda path: os.path.exists(os.path.join(ROOT, path))), [],
                         "handbook/domains/infra.md: name a command cargo xtask lists, "
                         "or a script with a justfile recipe (ci/R36)")

    def test_a_doc_above_a_recipes_attributes_is_its_doc(self):
        rs = recipes("# Test.\n[positional-arguments]\ntest *args:\n    cargo nextest run \"$@\"\n")
        self.assertTrue(rs["test"][0])

    def test_flags_a_missing_recipe_and_an_unlisted_task(self):
        rs = recipes("# Land.\nland:\n    scripts/land.sh\n\nbare:\n    true\n")
        self.assertEqual(set(rs), {"land", "bare"})
        self.assertFalse(rs["bare"][0])
        self.assertEqual(unknown_recipes([("README.md", "run `just land` then `just ship`")], rs),
                         ["README.md: just ship"])
        table = ("## Suites and tools\n\n| `scripts/land.sh` | x |\n| `python3 scripts/culprit.py` | y |\n"
                 "| `cargo xtask check` | z |\n| `cargo xtask gone --all` | w |\n| `.githooks/pre-commit` | v |\n")
        xtask = xtask_commands('const USAGE: &str = "usage: cargo xtask <command>\n  check   the gate\n";')
        self.assertEqual(xtask, {"check"})
        self.assertEqual(tasks_without_command(table_commands(table), rs, xtask, lambda p: p != ".githooks/pre-commit"),
                         ["python3 scripts/culprit.py", "cargo xtask gone --all", ".githooks/pre-commit"])

    def test_worklogs_and_folded_notes_are_history(self):
        self.assertTrue(is_history("plan/domains/infra/worklog.md", "# infra worklog\n"))
        self.assertTrue(is_history("plan/x/note.md", "# Note\n\n> Folded into [y](y.md), which is current.\n"))
        self.assertFalse(is_history("handbook/x.md", "# X\n\nSee below.\n> Folded into nothing\n"))


if __name__ == "__main__":
    unittest.main()
