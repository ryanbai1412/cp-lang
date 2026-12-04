//! arch's `doc-commands` rule (check doc.commands): every `scripts/` path, `xtask` command,
//! `cpl` command and `just` recipe a live doc names exists. Names come from source, so the
//! hook runs no binary. The handbook's and spec's other files are held to their script paths.
//! The lists come from xtask's `USAGE`, cpl-cli's help.rs and spec/tools/cli.md's command
//! table (built or designed), and the justfile. History is not checked: research, the corpus,
//! archives, worklogs, `decisions.md`, `CHANGELOG.md` and notes folded into another doc.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The commands a doc may name.
pub struct Known {
    xtask: BTreeSet<String>,
    cpl: BTreeSet<String>,
    just: BTreeSet<String>,
}

impl Known {
    fn read(root: &Path) -> Known {
        let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap_or_default();
        Known {
            xtask: xtask_commands(&read("xtask/src/main.rs")),
            cpl: cpl_commands(
                &read("crates/cpl-cli/src/help.rs"),
                &read("spec/tools/cli.md"),
            ),
            just: recipes(&read("justfile")),
        }
    }
}

/// Each live doc's dead names, by doc.
pub fn dead(root: &Path) -> BTreeMap<String, BTreeSet<String>> {
    let known = Known::read(root);
    let exists = |p: &str| path_exists(root, p);
    let tracked = |args: &[&str]| {
        let mut a = vec!["ls-files", "--"];
        a.extend(args);
        crate::output(root, "git", &a).unwrap_or_default()
    };
    let docs = tracked(&["*.md"]);
    // The handbook's and spec's other files (tables, cases) are held to their script paths.
    let data = tracked(&["handbook", "spec"]);
    let data = data.lines().filter(|f| !f.ends_with(".md"));
    let mut out = BTreeMap::new();
    for (rel, md) in docs
        .lines()
        .map(|f| (f, true))
        .chain(data.map(|f| (f, false)))
    {
        let text = std::fs::read_to_string(root.join(rel)).unwrap_or_default();
        if history(rel, &text) {
            continue;
        }
        let mut names = dead_in(&text, &known, &exists);
        names.retain(|n| md || n.starts_with("scripts/"));
        if !names.is_empty() {
            out.insert(rel.to_string(), names);
        }
    }
    out
}

/// Records of what was true then, which name the commands of their day.
fn history(rel: &str, text: &str) -> bool {
    let folded = || {
        let mut lines = text.lines();
        lines.next().is_some_and(|l| l.starts_with("# "))
            && (lines.find(|l| !l.trim().is_empty()))
                .is_some_and(|l| l.starts_with("> Folded into "))
    };
    ["research/", "corpus/", "plan/archive/"]
        .iter()
        .any(|h| rel.starts_with(h))
        || ["decisions.md", "CHANGELOG.md"].contains(&rel)
        || rel.rsplit('/').next() == Some("worklog.md")
        || folded()
}

/// The names in `text` that `known` and `exists` don't account for.
fn dead_in(text: &str, known: &Known, exists: &dyn Fn(&str) -> bool) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for path in script_refs(text) {
        if !exists(&path) {
            out.insert(path);
        }
    }
    let mut after = |prefixes: &[&str], kind: &str, set: &BTreeSet<String>| {
        for p in prefixes {
            for (i, _) in text.match_indices(p) {
                let w = word(&text[i + p.len()..]);
                if !w.is_empty() && !set.contains(w) {
                    out.insert(format!("{kind} {w}"));
                }
            }
        }
    };
    after(&["cargo xtask ", "`xtask "], "xtask", &known.xtask);
    after(&["`cpl "], "cpl", &known.cpl);
    after(&["`just "], "just", &known.just);
    for line in text.lines() {
        let l = line.trim_start_matches([' ', '\t']);
        let l = l.strip_prefix("$ ").unwrap_or(l);
        if let Some(rest) = l.strip_prefix("cpl ") {
            let w = word(rest);
            if !w.is_empty() && !known.cpl.contains(w) {
                out.insert(format!("cpl {w}"));
            }
        }
    }
    out
}

/// A command word at the start of `s`: a lowercase letter, then letters, digits, `_` or `-`.
fn word(s: &str) -> &str {
    if !s.starts_with(|c: char| c.is_ascii_lowercase()) {
        return "";
    }
    let end = s.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-'));
    &s[..end.unwrap_or(s.len())]
}

/// Each `scripts/...` path in `text` that isn't the tail of a longer path.
fn script_refs(text: &str) -> Vec<String> {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = Vec::new();
    for (i, _) in text.match_indices("scripts/") {
        if text[..i].ends_with(|c: char| word(c) || "./-".contains(c)) {
            continue;
        }
        let rest = &text[i..];
        let end = rest.find(|c: char| !(word(c) || "./*-".contains(c)));
        let path =
            rest[..end.unwrap_or(rest.len())].trim_end_matches(|c: char| !(word(c) || c == '*'));
        if path.len() > "scripts/".len() {
            out.push(path.to_string());
        }
    }
    out
}

/// Whether `path` names a file or directory, with `*` matching within one component.
fn path_exists(root: &Path, path: &str) -> bool {
    if !path.contains('*') {
        return root.join(path).exists();
    }
    let mut dirs = vec![root.to_path_buf()];
    for part in path.split('/').filter(|p| !p.is_empty()) {
        dirs = (dirs.iter())
            .flat_map(|d| crate::ws::listed(d))
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| glob(part, n))
            })
            .collect();
    }
    !dirs.is_empty()
}

fn glob(pat: &str, name: &str) -> bool {
    match pat.split_once('*') {
        None => pat == name,
        Some((head, tail)) => {
            let Some(rest) = name.strip_prefix(head) else {
                return false;
            };
            (0..=rest.len()).any(|i| rest.is_char_boundary(i) && glob(tail, &rest[i..]))
        }
    }
}

/// The commands `cargo xtask`'s `USAGE` lists: its lines indented two spaces.
fn xtask_commands(main_rs: &str) -> BTreeSet<String> {
    let start = "const USAGE: &str = \"";
    let Some(i) = main_rs.find(start) else {
        return BTreeSet::new();
    };
    let usage = &main_rs[i + start.len()..];
    let usage = &usage[..usage.find("\";").unwrap_or(usage.len())];
    (usage.lines())
        .filter_map(|l| l.strip_prefix("  ").filter(|r| !r.starts_with(' ')))
        .map(|r| word(r).to_string())
        .filter(|w| !w.is_empty())
        .collect()
}

/// The `cpl` commands cpl-cli builds (help.rs `name:`) and spec/tools/cli.md's table designs.
fn cpl_commands(help_rs: &str, cli_md: &str) -> BTreeSet<String> {
    let built = (help_rs.lines()).filter_map(|l| l.trim().strip_prefix("name: \""));
    let designed = (cli_md.lines()).filter_map(|l| l.strip_prefix("| `cpl "));
    (built.chain(designed))
        .map(|r| word(r).to_string())
        .filter(|w| !w.is_empty())
        .collect()
}

/// The justfile's recipe names: `name args...:` at the start of a line, not `name := value`.
fn recipes(justfile: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in justfile.lines() {
        let name = word(line);
        let rest = &line[name.len()..];
        let Some(colon) = rest.find(':') else {
            continue;
        };
        let args = &rest[..colon];
        if !name.is_empty()
            && (args.is_empty() || args.starts_with(char::is_whitespace))
            && !args.contains('=')
            && !rest[colon + 1..].starts_with('=')
        {
            out.insert(name.to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn flags_each_kind_of_dead_name_once() {
        let known = Known {
            xtask: set(&["check"]),
            cpl: set(&["run", "test"]),
            just: set(&["gen"]),
        };
        let text = "Run `scripts/gone.txt`, `scripts/here.txt`, `cargo xtask check`, `xtask nope`,\n\
                    `cpl run d.cp`, `cpl frob`, `just gen`, `just bench`; see `crates/x/scripts/y`.\n\
                    ```\n$ cpl zap\ncpl test d\n```\nAgain `scripts/gone.txt`.\n";
        let dead = dead_in(text, &known, &|p| p == "scripts/here.txt");
        let want = [
            "cpl frob",
            "cpl zap",
            "just bench",
            "scripts/gone.txt",
            "xtask nope",
        ];
        assert_eq!(dead, set(&want));
    }

    #[test]
    fn reads_the_command_lists_from_source() {
        let usage = "const USAGE: &str = \"usage: cargo xtask <command>\n  check   the gate\n       [--x]  more\n  land  push\";";
        assert_eq!(xtask_commands(usage), set(&["check", "land"]));
        let help = "    Info {\n        name: \"check\",\n";
        assert_eq!(
            cpl_commands(help, "| `cpl test d` | runs |\nsee `cpl other`\n"),
            set(&["check", "test"])
        );
        let just = "# doc\ncheck:\n    cargo xtask check\ntest *args:\nx := \"1\"\nset shell := [\"bash\"]\n";
        assert_eq!(recipes(just), set(&["check", "test"]));
    }

    #[test]
    fn worklogs_folded_notes_and_records_are_history() {
        assert!(history(
            "plan/domains/infra/worklog.md",
            "# infra worklog\n"
        ));
        assert!(history(
            "plan/x/note.md",
            "# Note\n\n> Folded into [y](y.md), which is current.\n"
        ));
        assert!(history("decisions.md", "# Decisions\n"));
        assert!(!history(
            "handbook/x.md",
            "# X\n\nSee below.\n> Folded into nothing\n"
        ));
    }

    #[test]
    fn a_star_matches_within_one_component() {
        assert!(glob("test_*.py", "test_justfile.py"));
        assert!(!glob("test_*.py", "test_justfile.pyc"));
        assert!(glob("*", ""));
    }
}
