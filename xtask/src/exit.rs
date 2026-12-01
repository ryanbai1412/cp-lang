//! `cargo xtask exit <step>`: runs a migration step's exit check
//! (`plan/next/migration.md`). A step is done only when its check passes.

use std::path::Path;

const MIGRATION: &str = "plan/next/migration.md";
const STEPS: [&str; 11] = [
    "m1", "m2", "m3", "m4", "m5", "m6", "m7", "m8", "m9", "m10", "m11",
];
const OLD_CRATES: [&str; 7] = [
    "cpl-syntax",
    "cpl-check",
    "cpl-ir",
    "cpl-interp",
    "cpl-codegen",
    "cpl-prover",
    "cpl-conform",
];
const PORTED_TOOLS: [&str; 6] = ["cli", "contest", "doc", "stress", "lsp", "lint"];

pub fn main(root: &Path, args: &[String]) -> bool {
    let steps: Vec<&str> = match args.first().map(String::as_str) {
        Some("--all") | None => STEPS.to_vec(),
        Some(s) => vec![s],
    };
    let mut ok = true;
    for step in steps {
        let failures = check(root, step);
        let verdict = if failures.is_empty() { "pass" } else { "open" };
        println!("{step}: {verdict}");
        for f in &failures {
            println!("  {f}");
        }
        ok &= failures.is_empty();
    }
    ok
}

/// What still stands between `step` and its exit; empty when it passes.
fn check(root: &Path, step: &str) -> Vec<String> {
    let mut out = Vec::new();
    match step {
        "m1" => {
            out.extend(
                unreferenced_scripts(root)
                    .into_iter()
                    .map(|s| format!("scripts/{s} is run by nothing")),
            );
            for doc in files(&root.join("handbook/process"), "md") {
                if !read(&doc).contains("> Deprecated") {
                    out.push(format!("{} is not marked deprecated", rel(root, &doc)));
                }
            }
            let workflows = files(&root.join(".github/workflows"), "yml").len();
            if workflows > 6 {
                out.push(format!("{workflows} workflows (at most 6)"));
            }
        }
        "m2" => {
            if read(&root.join("plan/next/baseline.tsv")).trim().is_empty() {
                out.push("plan/next/baseline.tsv is missing or empty".into());
            }
        }
        "m5" => {
            if read(&root.join("crates/cpl-fmt/Cargo.toml")).contains("cpl-syntax") {
                out.push("cpl-fmt still depends on cpl-syntax".into());
            }
        }
        "m6" => {
            for tool in PORTED_TOOLS {
                let src = root.join(format!("crates/cpl-{tool}"));
                let uses: usize = (files(&src, "rs").iter())
                    .map(|f| {
                        let t = read(f);
                        t.matches("cpl_syntax::").count() + t.matches("today::").count()
                    })
                    .sum();
                if uses > 0 {
                    out.push(format!(
                        "cpl-{tool}: {uses} uses of the old AST or `today::`"
                    ));
                }
            }
        }
        "m7" => {
            for name in OLD_CRATES {
                if root.join("crates").join(name).exists() {
                    out.push(format!("crates/{name} still exists"));
                }
            }
        }
        _ if STEPS.contains(&step) => out.push(format!("no automated check yet: see {MIGRATION}")),
        _ => out.push(format!("unknown step; steps are {}", STEPS.join(", "))),
    }
    out
}

/// Scripts nothing runs: no workflow, hook, xtask command, crate or other
/// script names the file, imports it as a Python module, or names the
/// package directory it sits in.
fn unreferenced_scripts(root: &Path) -> Vec<String> {
    let texts: Vec<(String, String)> = [".github", ".githooks", "xtask", "scripts", "crates"]
        .iter()
        .flat_map(|d| files(&root.join(d), ""))
        .map(|f| (rel(root, &f), read(&f)))
        .collect();
    let scripts = root.join("scripts");
    let mut out = Vec::new();
    for path in files(&scripts, "") {
        let own = rel(root, &path);
        let name = rel(&scripts, &path);
        let file = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let stem = file.strip_suffix(".py");
        let package = name
            .split_once('/')
            .map(|(dir, _)| format!("scripts/{dir}/"));
        let others = texts.iter().filter(|(p, _)| *p != own);
        let used = others.into_iter().any(|(p, text)| {
            text.contains(file)
                || stem.is_some_and(|m| imports(text, m))
                || package.as_ref().is_some_and(|dir| {
                    let dir_name = &dir["scripts/".len()..dir.len() - 1];
                    !p.starts_with(dir.as_str()) && text.contains(dir_name)
                })
        });
        if !used {
            out.push(name);
        }
    }
    out
}

/// Whether `text` has a Python `import`/`from` line naming module `m`.
fn imports(text: &str, m: &str) -> bool {
    text.lines().map(str::trim_start).any(|l| {
        (l.starts_with("import ") || l.starts_with("from "))
            && l.split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .any(|w| w == m)
    })
}

/// Files under `dir` with extension `ext` (any when empty), skipping `target`.
fn files(dir: &Path, ext: &str) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            if p.file_name()
                .is_some_and(|n| n != "target" && n != "__pycache__")
            {
                out.extend(files(&p, ext));
            }
        } else if ext.is_empty() || p.extension().is_some_and(|x| x == ext) {
            out.push(p);
        }
    }
    out.sort();
    out
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_default()
}

fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root).unwrap_or(p).display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_python_import_counts_as_a_reference() {
        assert!(imports("import os\nfrom retry import retry\n", "retry"));
        assert!(imports("from specgate import bugcatch as bc", "bugcatch"));
        assert!(!imports("# retry later\nx = retry_count", "retry"));
    }

    #[test]
    fn every_plan_step_has_an_exit_and_back() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let plan = read(&root.join(MIGRATION));
        let listed: Vec<&str> = (plan.lines())
            .filter_map(|l| l.strip_prefix("| m")?.split_whitespace().next())
            .collect();
        let listed: Vec<String> = listed.iter().map(|n| format!("m{n}")).collect();
        assert_eq!(listed, STEPS, "{MIGRATION}'s steps and xtask exit's differ");
    }
}
