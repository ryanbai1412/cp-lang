//! `cargo xtask exit <step>`: runs a migration step's exit check
//! (`plan/next/migration.md`). A step is done only when its check passes.

use std::path::Path;

const MIGRATION: &str = "plan/next/migration.md";
const STEPS: [&str; 25] = [
    "p1.1", "p1.2", "p1.3", "p1.3b", "p1.4", "p1.5", "p1.5a", "p1.6", "p1.7", "p1.7a", "p1.8",
    "p1.9", "p1.10", "p2.1", "p2.2", "p2.2a", "p2.3", "p2.4", "p2.5", "p2.6", "p2.7", "p2.8",
    "p2.9", "p2.10", "p2.11",
];
const STATUS: &str = "tests/status.tsv";
const STATUS_HEADER: &str = "case\tstage\tconfig\tverdict\tnote";
/// The crates p1.4 takes out of the driver's manifest, dev-dependencies included.
const DRIVER_DROPS: [&str; 6] = [
    "cpl-facade",
    "cpl-conform",
    "cpl-judge",
    "cpl-contract",
    "cpl-env",
    "cpl-wait",
];
/// Where p1.5 puts each layer's context trait (db.md): only the driver implements them.
const CONTEXTS: [(&str, &str); 3] = [
    ("items", "crates/cpl-items/src/decls/collect/merge.rs"),
    ("check", "crates/cpl-check/src/lib.rs"),
    ("own", "crates/cpl-own/src/inputs.rs"),
];
/// p1.3's hook budget, in seconds.
const HOOK_S: f64 = 10.0;
/// The timed checks p1.3b builds, each with the command that records a result.
const BENCHES: [(&str, &str); 2] = [
    ("bench.check-cold", "cargo xtask work --time --record"),
    ("bench.corpus-front", "cargo xtask front --record"),
];
/// The searches p1.5 moves from the checker into `cpl-items::solve` (items.md).
const MOVED_SEARCHES: [&str; 4] = [
    "fn ret_cycles",
    "fn head_impl",
    "fn result_sccs",
    "fn blanket_holds",
];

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
pub fn check(root: &Path, step: &str) -> Vec<String> {
    let mut out = crate::links::step_unbuilt(root, step);
    out.extend(crate::suites::step_unrun(root, step));
    match step {
        "p1.1" => {
            out.extend(key_set(root));
            if files(&root.join("plan/next/baseline"), "").is_empty() {
                out.push("plan/next/baseline/ holds no tool-test baseline".into());
            }
        }
        "p1.2" => {
            out.extend(key_set(root));
            out.extend(agreement(root));
            for old in [
                "crates/cpl-driver/tests/passing.txt",
                "crates/cpl-driver/tests/wrong.tsv",
            ] {
                if root.join(old).exists() {
                    out.push(format!("{old}: an old list still exists"));
                }
            }
        }
        "p1.3" => {
            out.extend(
                (crate::gap::stale(root).into_iter())
                    .map(|s| format!("{}: stale cell (xtask gap --fix): {s}", crate::gap::GAP)),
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
            let start = std::time::Instant::now();
            let hook = crate::run(root, ".githooks/pre-commit", &[]);
            let took = start.elapsed().as_secs_f64();
            match hook {
                false => out.push(".githooks/pre-commit failed".into()),
                true if took >= HOOK_S => out.push(format!(
                    ".githooks/pre-commit took {took:.1} s (under {HOOK_S} s)"
                )),
                true => {}
            }
        }
        "p1.3b" => {
            out.extend(unrecorded(root));
            let recorded = read(&root.join(crate::metrics::METRICS));
            for (name, file) in crate::work::REFERENCES {
                if !recorded.contains(&format!("work.{name}.keys")) {
                    out.push(format!(
                        "{file}: no work counts recorded (xtask work --fix)"
                    ));
                }
            }
        }
        "p1.4" => {
            let manifest = read(&root.join("crates/cpl-driver/Cargo.toml"));
            for dep in DRIVER_DROPS {
                if manifest.contains(&format!("{dep}.workspace")) {
                    out.push(format!("cpl-driver still depends on {dep}"));
                }
            }
            for bin in ["src/main.rs", "src/bin"] {
                if root.join("crates/cpl-driver").join(bin).exists() {
                    out.push(format!(
                        "crates/cpl-driver/{bin}: the driver holds a binary"
                    ));
                }
            }
        }
        "p1.5" => out.extend(crate_shape(root)),
        "p1.5a" => out.extend(rows_unpassed(root, VIEW_ROWS)),
        "p1.6" => {
            out.extend(crate::forms::check(root, false));
            // A verifier fault is an internal diagnostic naming its stage: `Raw IR: ...`; a
            // `status: CASE check next` debt row owes its fix to a later step.
            let status = read(&root.join("tests/status.tsv"));
            let faults = (status.lines())
                .filter(|l| IR_STAGES.iter().any(|s| l.contains(&format!("{s} IR: "))))
                .filter_map(|l| l.split('\t').next());
            let ledger = read(&root.join(crate::debt::LEDGER));
            let owed: Vec<String> = (crate::debt::parse(&ledger).unwrap_or_default().iter())
                .flat_map(crate::debt::items)
                .filter_map(|i| i.strip_prefix("status: ").map(String::from))
                .collect();
            let owed = |c: &str| owed.iter().any(|o| o == &format!("{c} check next"));
            let faults: std::collections::BTreeSet<&str> = faults.filter(|c| !owed(c)).collect();
            out.extend(
                faults
                    .iter()
                    .map(|c| format!("{c}: the IR verifier refuses it")),
            );
        }
        "p1.7" => {
            out.extend(crate::coverage::ownership_rules(root));
            out.extend(crate::coverage::callee_edits(root));
            out.extend(crate::coverage::own_stages(root));
            out.extend(crate::coverage::std_clean(root));
        }
        "p1.8" => out.extend(crate::links::phase_unproven(root, 1)),
        "p2.1" => out.extend(shortcuts_left(root, &["facade-uses", "word-at"])),
        "p2.9" => out.extend(crate::links::phase_unproven(root, 2)),
        // Their checks.toml rows are the whole exit.
        "p1.7a" | "p1.9" | "p1.10" | "p2.2a" | "p2.10" | "p2.11" => {}
        _ if STEPS.contains(&step) => out.push(format!("no automated check yet: see {MIGRATION}")),
        _ => out.push(format!("unknown step; steps are {}", STEPS.join(", "))),
    }
    out
}

/// The verifier's stages, as a fault's message names them (cpl-ir's `verify::Stage`).
const IR_STAGES: [&str; 5] = ["Generic", "Instances", "Raw", "Canonical", "Optimized"];

/// p1.5a's named rows: view coercion (R07.4.17, R07.5.11), the derived laws and `laws_hold`.
const VIEW_ROWS: &[&str] = &[
    "ownership/fn-named-push-after.cp",
    "ownership/fn-named-assign-after.cp",
    "core-05/view-assigned-into-typed-var.cp",
    "core-07/slice-reads-as-its-source.cp",
    "core-07/indexed-param-takes-views.cp",
    "core-08/laws-are-a-derived-member.cp",
    "core-08/trait-laws-are-a-derived-member.cp",
    "core-08/laws-hold.cp",
    "core-08/trait-law-calls-impl-fn.cp",
];

/// Each of `cases` whose check or interpreter row in `tests/status.tsv` is missing or not a pass.
fn rows_unpassed(root: &Path, cases: &[&str]) -> Vec<String> {
    let status = read(&root.join("tests/status.tsv"));
    let verdict = |case: &str, stage: &str, config: &str| {
        (status.lines().map(|l| l.split('\t').collect::<Vec<_>>()))
            .find(|f| f.len() > 3 && f[..3] == [case, stage, config])
            .map(|f| f[3].to_string())
    };
    let mut out = Vec::new();
    for case in cases {
        for (stage, config) in [("check", "next"), ("run", "interp")] {
            match verdict(case, stage, config).as_deref() {
                Some("pass") => {}
                v => out.push(format!(
                    "{case} [{stage} {config}]: {}",
                    v.unwrap_or("no row")
                )),
            }
        }
    }
    out
}

/// The cases on disk (`spec/conformance/**.cp`, cpl-driver's `tests/programs/*.cp`) against the
/// cases `tests/status.tsv` has rows for: the two sets are equal, and the file is long format.
/// p1.5: one primitive table, a context trait per layer, the searches in items.
fn crate_shape(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    if root.join("crates/cpl-prim").exists() {
        out.push("crates/cpl-prim still exists (merged into cpl-ops and cpl-ty)".into());
    }
    for (layer, file) in CONTEXTS {
        if !read(&root.join(file)).contains("pub trait Cx") {
            out.push(format!("{file}: no `{layer}::Cx` context trait"));
        }
    }
    for f in files(&root.join("crates/cpl-check/src"), "rs") {
        let text = read(&f);
        for search in MOVED_SEARCHES.iter().filter(|s| text.contains(**s)) {
            out.push(format!(
                "{}: `{search}` belongs in cpl-items::solve",
                rel(root, &f)
            ));
        }
    }
    out
}

fn key_set(root: &Path) -> Vec<String> {
    let text = read(&root.join(STATUS));
    if text.lines().next() != Some(STATUS_HEADER) {
        return vec![format!("{STATUS}: not the long-format header")];
    }
    let rows: std::collections::BTreeSet<&str> = text
        .lines()
        .skip(1)
        .filter_map(|l| l.split('\t').next())
        .collect();
    let conf = root.join("spec/conformance");
    let own = root.join("crates/cpl-driver/tests/programs");
    let disk: std::collections::BTreeSet<String> = (files(&conf, "cp").iter())
        .map(|p| rel(&conf, p))
        .chain((files(&own, "cp").iter()).map(|p| format!("next/{}", rel(&own, p))))
        .collect();
    let missing = disk.iter().filter(|id| !rows.contains(id.as_str()));
    let extra = rows.iter().filter(|id| !disk.contains(**id));
    (missing.map(|id| format!("{id}: a case with no row in {STATUS}")))
        .chain(extra.map(|id| format!("{id}: a row in {STATUS} for no case")))
        .collect()
}

/// `case.agree`'s coverage: every case the interpreter ran was also run by the engine and on
/// canonical IR (a case past the interpreter's depth, whose interp row is `unbuilt`, has none).
fn agreement(root: &Path) -> Vec<String> {
    let text = read(&root.join(STATUS));
    let mut by: std::collections::BTreeMap<&str, Vec<(&str, &str)>> = Default::default();
    for l in text.lines().skip(1) {
        let c: Vec<&str> = l.split('\t').collect();
        if let [case, stage, config, verdict, ..] = c[..] {
            by.entry(case).or_default().push((stage, config));
            if (stage, config) == ("run", "interp") && verdict == "unbuilt" {
                by.entry(case).or_default().push(("unbuilt", ""));
            }
        }
    }
    let mut out = Vec::new();
    for (case, rows) in by {
        let has = |k: (&str, &str)| rows.contains(&k);
        if has(("run", "interp")) && !has(("unbuilt", "")) {
            for config in ["engine", "canonical"] {
                if !has(("run", config)) {
                    out.push(format!(
                        "{case}: the interpreter ran it, the {config} did not"
                    ));
                }
            }
        }
    }
    out
}

/// Scripts nothing runs: no workflow, hook, xtask command, crate or other
/// script names the file, imports it as a Python module, or names the
/// package directory it sits in.
pub fn unreferenced_scripts(root: &Path) -> Vec<String> {
    let texts: Vec<(String, String)> = [".github", ".githooks", "xtask", "scripts", "crates"]
        .iter()
        .flat_map(|d| files(&root.join(d), ""))
        .chain([root.join("justfile")])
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
                || (file.starts_with("test_") && text.contains("-p test_*.py"))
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

/// Each `scripts/...` file a workflow, hook, justfile recipe or xtask names that doesn't exist
/// (arch.no-dead's other half: a deleted script leaves its callers failing only when they run).
pub fn missing_scripts(root: &Path) -> Vec<String> {
    let found = dead_refs(root, &[".github", ".githooks", "xtask/src"], &["justfile"]);
    (found.into_iter())
        .map(|(at, named)| format!("{at} names {named}, which doesn't exist (arch.no-dead)"))
        .collect()
}

/// Each live doc's `(file, script)` naming a deleted script: a check the doc says runs and
/// nothing does. Ratcheted per file in `arch-allow.toml` (`doc-dead-scripts`).
pub fn dead_doc_scripts(root: &Path) -> Vec<(String, String)> {
    dead_refs(root, &["handbook", "spec"], &["AGENTS.md", "REPO.md"])
}

fn dead_refs(root: &Path, dirs: &[&str], top: &[&str]) -> Vec<(String, String)> {
    let texts = (dirs.iter())
        .flat_map(|d| files(&root.join(d), ""))
        .chain(top.iter().map(|f| root.join(f)));
    let mut out = std::collections::BTreeSet::new();
    for f in texts {
        let at = rel(root, &f);
        for named in script_paths(&read(&f)) {
            if !root.join(&named).exists() {
                out.insert((at.clone(), named));
            }
        }
    }
    out.into_iter().collect()
}

/// The `scripts/NAME.EXT` paths in `text`, for a script extension.
fn script_paths(text: &str) -> Vec<String> {
    let word = |c: char| c.is_ascii_alphanumeric() || "_./-".contains(c);
    let mut out = Vec::new();
    for (i, _) in text.match_indices("scripts/") {
        if text[..i].ends_with(word) {
            continue;
        }
        let end = text[i..].find(|c| !word(c)).map_or(text.len(), |n| i + n);
        let path = text[i..end].trim_end_matches('.');
        if [".py", ".sh", ".mjs", ".js"]
            .iter()
            .any(|x| path.ends_with(x))
        {
            out.push(path.to_string());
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
pub fn files(dir: &Path, ext: &str) -> Vec<std::path::PathBuf> {
    crate::ws::tree(dir, ext, &[])
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_default()
}

fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root).unwrap_or(p).display().to_string()
}

/// The counted shortcuts a step must have cleared: any `rules` entry left in `arch-allow.toml`.
fn shortcuts_left(root: &Path, rules: &[&str]) -> Vec<String> {
    let text = std::fs::read_to_string(root.join("arch-allow.toml")).unwrap_or_default();
    let counts = crate::allow::parse(&text);
    let mut out = Vec::new();
    for rule in rules {
        for (key, n) in counts.get(*rule).into_iter().flatten() {
            out.push(format!(
                "arch-allow.toml still allows {n} `{rule}` in {key}"
            ));
        }
    }
    out
}

/// Each of p1.3b's [`BENCHES`] with no result in [`crate::front::BENCH`]: built is not
/// recorded, and the step promises both.
fn unrecorded(root: &Path) -> Vec<String> {
    let bench = read(&root.join(crate::front::BENCH));
    (BENCHES.iter())
        .filter(|(check, _)| !crate::front::recorded(&bench, check))
        .map(|(check, how)| {
            format!(
                "{}: no {check} result recorded ({how})",
                crate::front::BENCH
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bench_built_but_never_recorded_holds_p1_3b_open() {
        let root = std::env::temp_dir().join(format!("xtask-p13b-{}", std::process::id()));
        let bench = root.join(crate::front::BENCH);
        std::fs::create_dir_all(bench.parent().unwrap()).unwrap();
        let header = "check\tcommit\tthreads\tresult\n";
        crate::artifact::write(&bench, header).unwrap();
        let none = unrecorded(&root);
        let row = "bench.corpus-front\tabc\t8\tfront end: 3 cases\n";
        crate::artifact::write(&bench, format!("{header}{row}")).unwrap();
        let one = unrecorded(&root);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(none.len(), 2, "{none:?}");
        assert_eq!(one.len(), 1, "{one:?}");
        assert!(one[0].contains("no bench.check-cold result"), "{one:?}");
        assert!(
            one[0].contains("cargo xtask work --time --record"),
            "{one:?}"
        );
    }

    #[test]
    fn a_search_left_in_the_checker_holds_p1_5_open() {
        let root = std::env::temp_dir().join(format!("xtask-p15-{}", std::process::id()));
        let src = root.join("crates/cpl-check/src");
        std::fs::create_dir_all(&src).unwrap();
        crate::artifact::write(src.join("oblige.rs"), "fn head_impl() {}").unwrap();
        let open = super::crate_shape(&root);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(
            open.iter().any(|f| f.contains("`fn head_impl` belongs")),
            "{open:?}"
        );
        assert!(open.iter().any(|f| f.contains("`check::Cx`")), "{open:?}");
    }
    #[test]
    fn script_paths_are_whole_names_with_a_script_extension() {
        // Spelled so the fixture's own paths aren't references.
        let text = "run: S/check.sh --fast\n# see S/a/b.py.\nmy-S/x.py S/dir/ S/c.mjs";
        let text = text.replace("S/", concat!("scr", "ipts/"));
        let want =
            ["check.sh", "a/b.py", "c.mjs"].map(|p| format!("{}{p}", concat!("scr", "ipts/")));
        assert_eq!(script_paths(&text), want);
    }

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
        let listed: Vec<String> = (plan.lines())
            .filter_map(|l| l.strip_prefix("| p")?.split_whitespace().next())
            .filter(|n| !n.contains('-'))
            .map(|n| format!("p{n}"))
            .fold(Vec::new(), |mut v, n| {
                if !v.contains(&n) {
                    v.push(n);
                }
                v
            });
        assert_eq!(listed, STEPS, "{MIGRATION}'s steps and xtask exit's differ");
    }
}
