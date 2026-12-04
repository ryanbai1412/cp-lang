"""One command per task (ci/R36): every recipe says what it does in `just --list`,
and every script in infra's "Suites and tools" table (the contributor workflow)
runs from a recipe. That every command a live doc names exists, `just` recipes
included, is `cargo xtask arch`'s `doc-commands` rule (check doc.commands)."""
import os
import re
import shutil
import subprocess
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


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


def table_commands(text):
    """Each row's command in the "Suites and tools" table: its first code span."""
    out = []
    for part in re.split(r"(?m)^## ", text)[1:]:
        if part.startswith("Suites and tools"):
            out += re.findall(r"(?m)^\| `([^`]+)`", part)
    return out


def scripts_without_recipe(commands, rs):
    """The table's script commands no recipe runs (`cargo xtask` rows are arch's to check)."""
    bodies = "\n".join(b for _, b in rs.values()).replace("test_*", "test_")
    return [c for c in commands if (m := re.search(r"(scripts/[\w./*-]+)", c))
            and m.group(1).replace("test_*", "test_") not in bodies]


class JustfileTest(unittest.TestCase):
    def setUp(self):
        with open(os.path.join(ROOT, "justfile"), encoding="utf-8") as f:
            self.recipes = recipes(f.read())

    @unittest.skipUnless(shutil.which("just"), "just is not installed")
    def test_just_parses_the_justfile(self):
        # A comment that swallows the recipe line under it still reads as a recipe to
        # recipes() but breaks every `just` call (0b6150bd8).
        run = subprocess.run(["just", "--summary"], cwd=ROOT, capture_output=True, text=True)
        self.assertEqual(run.returncode, 0, run.stderr)

    def test_every_recipe_says_what_it_does(self):
        self.assertEqual([n for n, (doc, _) in self.recipes.items() if not doc and n != "default"], [],
                         "put a `# ...` comment above each recipe so `just --list` explains it (ci/R36)")

    def test_every_handbook_script_has_a_recipe(self):
        with open(os.path.join(ROOT, "handbook", "domains", "infra.md"), encoding="utf-8") as f:
            commands = table_commands(f.read())
        self.assertGreater(len(commands), 5)
        self.assertEqual(scripts_without_recipe(commands, self.recipes), [],
                         "handbook/domains/infra.md: give each script a justfile recipe (ci/R36)")

    def test_a_doc_above_a_recipes_attributes_is_its_doc(self):
        rs = recipes("# Test.\n[positional-arguments]\ntest *args:\n    cargo nextest run \"$@\"\n")
        self.assertTrue(rs["test"][0])

    def test_flags_an_undocumented_recipe_and_a_script_without_one(self):
        rs = recipes("# Land.\nland:\n    scripts/land.sh\n\nbare:\n    true\n")
        self.assertEqual(set(rs), {"land", "bare"})
        self.assertFalse(rs["bare"][0])
        table = ("## Suites and tools\n\n| `scripts/land.sh` | x |\n| `python3 scripts/culprit.py` | y |\n"
                 "| `cargo xtask check` | z |\n| `.githooks/pre-commit` | v |\n")
        self.assertEqual(scripts_without_recipe(table_commands(table), rs), ["python3 scripts/culprit.py"])


if __name__ == "__main__":
    unittest.main()
