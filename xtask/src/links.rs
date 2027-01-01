//! The links between the planning files that a machine can hold: every requirement's checks
//! exist in `plan/next/checks.toml`, every check is whole, and every rule `AGENTS.md` states
//! names the check that enforces it, and every row of the testing design's capability grid
//! names a check (checks req.linked, arch.agents-rules and grid.sync).
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const CHECKS: &str = "plan/next/checks.toml";
const REQUIREMENTS: &str = "plan/next/requirements.toml";
const COMPONENTS: &str = "plan/next/design/components.toml";
const AGENTS: &str = "AGENTS.md";
const TESTING: &str = "plan/next/design/testing.md";
const AGENTS_MAX_LINES: usize = 150;
const CHECK_FIELDS: [&str; 5] = ["id", "step", "tier", "oracle", "built"];

pub type Table = Vec<(String, String)>;

/// Each `[[check]]`'s fields, in file order.
fn checks(text: &str) -> Vec<Table> {
    tables(text, "[[check]]")
}

/// Each `header` table's `key = value` fields, in file order; other tables are skipped.
pub fn tables(text: &str, header: &str) -> Vec<Table> {
    let mut out: Vec<Table> = Vec::new();
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == header;
            if inside {
                out.push(Vec::new());
            }
        } else if let (true, false, Some(row), Some((k, v))) = (
            inside,
            line.starts_with('#'),
            out.last_mut(),
            line.split_once('='),
        ) {
            row.push((k.trim().into(), v.trim().trim_matches('"').into()));
        }
    }
    out
}

pub fn field<'a>(t: &'a Table, k: &str) -> Option<&'a str> {
    t.iter().find(|(f, _)| f == k).map(|(_, v)| v.as_str())
}

fn cited(field: &str) -> Vec<String> {
    (field.split(','))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

/// Requirements whose component's phase is at most `upto` that cite no check, or, with
/// `built`, cite a check not yet built (req.linked: built before the phase exits).
pub fn unproven(
    checks_text: &str,
    reqs_text: &str,
    components: &str,
    upto: u8,
    built: bool,
) -> Vec<String> {
    let phase: BTreeMap<&str, u8> = (components.lines())
        .skip_while(|l| l.trim() != "[phase]")
        .skip(1)
        .take_while(|l| !l.trim_start().starts_with('['))
        .filter_map(|l| l.split_once('='))
        .filter_map(|(k, v)| Some((k.trim(), v.trim().parse().ok()?)))
        .collect();
    let done: BTreeSet<String> = (checks(checks_text).iter())
        .filter(|c| field(c, "built") == Some("true"))
        .filter_map(|c| field(c, "id").map(String::from))
        .collect();
    let mut out = Vec::new();
    for r in tables(reqs_text, "[[req]]") {
        let (id, comp) = (
            field(&r, "id").unwrap_or("?"),
            field(&r, "component").unwrap_or("?"),
        );
        if !phase.get(comp).is_some_and(|p| *p <= upto) {
            continue;
        }
        let cs = cited(field(&r, "check").unwrap_or(""));
        if cs.is_empty() {
            out.push(format!(
                "{REQUIREMENTS}: {id} (phase {}) cites no check",
                phase[comp]
            ));
        }
        if built {
            out.extend(
                (cs.iter().filter(|c| !done.contains(*c)))
                    .map(|c| format!("{REQUIREMENTS}: {id} rests on {c}, not built")),
            );
        }
    }
    out
}

/// What is wrong with the links between checks.toml, requirements.toml and AGENTS.md.
pub fn errors(checks_text: &str, reqs_text: &str, agents: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut ids = BTreeSet::new();
    for c in checks(checks_text) {
        let get = |k: &str| c.iter().find(|(f, _)| f == k).map(|(_, v)| v.as_str());
        let id = get("id").unwrap_or("?").to_string();
        for f in CHECK_FIELDS {
            if get(f).is_none() {
                out.push(format!("{CHECKS}: check {id} has no `{f}`"));
            }
        }
        if !ids.insert(id.clone()) {
            out.push(format!("{CHECKS}: check {id} repeated"));
        }
    }
    for line in reqs_text.lines().map(str::trim) {
        if let Some(v) = line.strip_prefix("check = ") {
            for id in cited(v.trim_matches('"')) {
                if !ids.contains(&id) {
                    out.push(format!("{REQUIREMENTS}: check {id} is not in {CHECKS}"));
                }
            }
        }
    }
    let n = agents.lines().count();
    if n >= AGENTS_MAX_LINES {
        out.push(format!("{AGENTS}: {n} lines (under {AGENTS_MAX_LINES})"));
    }
    let rules = (agents.lines())
        .skip_while(|l| *l != "## Rules")
        .skip(1)
        .take_while(|l| !l.starts_with("## "));
    let mut any = false;
    for rule in rules.filter(|l| l.starts_with("- ")) {
        any = true;
        let named = rule
            .split_once("[check: ")
            .and_then(|(_, r)| r.split_once(']'))
            .map(|(c, _)| cited(c));
        match named {
            None => out.push(format!("{AGENTS}: rule names no check: {rule}")),
            Some(cs) => out.extend(
                (cs.into_iter().filter(|c| !ids.contains(c)))
                    .map(|c| format!("{AGENTS}: rule cites {c}, which {CHECKS} lacks")),
            ),
        }
    }
    if !any {
        out.push(format!(
            "{AGENTS}: no `## Rules` section of `- ... [check: id]` lines"
        ));
    }
    out
}

/// Grid rows of the testing design (section 2) whose last cell, `Check`, names no check in
/// checks.toml. `—` marks a row the design itself says has no test (it is a review).
pub fn grid_errors(testing: &str, checks_text: &str) -> Vec<String> {
    let table = checks(checks_text);
    let ids: BTreeSet<_> = table.iter().filter_map(|c| field(c, "id")).collect();
    let mut out = Vec::new();
    let mut rows = 0;
    let grid = (testing.lines())
        .skip_while(|l| !l.starts_with("## 2."))
        .take_while(|l| !l.starts_with("## 3."));
    for line in grid.filter(|l| l.starts_with("| ")) {
        let cells: Vec<_> = line
            .trim_end_matches('|')
            .split('|')
            .map(str::trim)
            .collect();
        if matches!(cells.get(1), Some(&("Failure" | "Feature" | "Id"))) {
            if cells.last() != Some(&"Check") {
                out.push(format!(
                    "{TESTING}: grid table has no `Check` column: {line}"
                ));
            }
            continue;
        }
        rows += 1;
        let check = cells.last().copied().unwrap_or("");
        if check == "—" {
            continue;
        }
        let named = cited(check);
        if named.is_empty() {
            out.push(format!("{TESTING}: grid row names no check: {line}"));
        }
        out.extend(
            (named.into_iter().filter(|c| !ids.contains(c.as_str())))
                .map(|c| format!("{TESTING}: grid row cites {c}, which {CHECKS} lacks")),
        );
    }
    if rows == 0 {
        out.push(format!("{TESTING}: no capability grid rows under `## 2.`"));
    }
    out
}

/// Where a check's `run` reaches tests: `cargo xtask test --all`'s crates, or a nextest or
/// cargo test run's `-p` packages (its arguments before `--`). A run is `&&`-joined commands;
/// `None` when none is a test runner.
fn reach(run: &str) -> Result<Option<Vec<Vec<String>>>, String> {
    let mut out = Vec::new();
    for part in run.split("&&").map(str::trim) {
        let runner =
            (part.strip_prefix("cargo nextest run ")).or_else(|| part.strip_prefix("cargo test "));
        if part == "cargo xtask test --all" {
            out.push(Vec::new());
        } else if let Some(rest) = runner {
            let words: Vec<&str> = rest.split_whitespace().take_while(|w| *w != "--").collect();
            let packages = (words.windows(2))
                .filter(|w| w[0] == "-p")
                .map(|w| w[1].to_string())
                .collect();
            out.push(packages);
        } else if part.starts_with("cargo xtask test") {
            return Err(format!("`{part}` is no test command arch reads"));
        }
    }
    Ok((!out.is_empty()).then_some(out))
}

/// Every `#[test]` fn under `crates/` and `xtask/`: its name and the crates that define one.
fn test_fns(root: &Path) -> BTreeMap<String, BTreeSet<String>> {
    let files =
        (["crates", "xtask"].iter()).flat_map(|d| crate::ws::tree(&root.join(d), "rs", &[]));
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for f in files {
        let rel = f
            .strip_prefix(root)
            .unwrap_or(&f)
            .to_string_lossy()
            .into_owned();
        let krate = match rel.strip_prefix("crates/") {
            Some(r) => r.split('/').next().unwrap_or("").to_string(),
            None => "xtask".to_string(),
        };
        let text = std::fs::read_to_string(&f).unwrap_or_default();
        let mut test = false;
        for line in text.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix("fn ").filter(|_| test) {
                let name = name.split(['(', '<']).next().unwrap_or("");
                out.entry(name.into()).or_default().insert(krate.clone());
            }
            if !line.is_empty() && !line.starts_with("#[") && !line.starts_with("//") {
                test = false;
            }
            test |= line == "#[test]";
        }
    }
    out
}

/// A built check whose `run` runs tests names them in `tests`, each a `#[test]` fn in a crate
/// `run` reaches (with suites::unrun, which holds that the check's tier runs `run`): so a
/// check can't claim tests nothing runs.
pub fn run_errors(checks_text: &str, found: &BTreeMap<String, BTreeSet<String>>) -> Vec<String> {
    let mut out = Vec::new();
    for c in checks(checks_text) {
        let id = field(&c, "id").unwrap_or("?");
        let (Some(run), Some("true")) = (field(&c, "run"), field(&c, "built")) else {
            continue;
        };
        let named = cited(field(&c, "tests").unwrap_or(""));
        // The CI matrix splits these tests across jobs. The executable audit
        // checks group membership and ignored tests against nextest discovery.
        if matches!(
            run.split(" && ").next(),
            Some(
                "python3 scripts/test_map.py --ci main" | "python3 scripts/test_map.py --ci cases"
            )
        ) {
            if named.is_empty() {
                out.push(format!(
                    "{CHECKS}: {id}: name the tests this check requires"
                ));
            }
            for t in named {
                if !found.contains_key(&t) {
                    out.push(format!("{CHECKS}: {id}: `{t}` is no #[test] fn"));
                }
            }
            continue;
        }
        let reached = match reach(run) {
            Err(e) => {
                out.push(format!("{CHECKS}: {id}: {e}"));
                continue;
            }
            Ok(None) if !named.is_empty() => {
                out.push(format!(
                    "{CHECKS}: {id}: names tests, but `{run}` runs none"
                ));
                continue;
            }
            Ok(None) => continue,
            Ok(Some(r)) => r,
        };
        if named.is_empty() {
            out.push(format!(
                "{CHECKS}: {id}: `{run}` runs tests; name the check's in `tests`"
            ));
        }
        let reaches = |k: &str| {
            (reached.iter()).any(|ps| match ps.is_empty() {
                true => crate::check::all_tested(k),
                false => ps.iter().any(|p| p == k),
            })
        };
        for t in named {
            match found.get(&t) {
                None => out.push(format!("{CHECKS}: {id}: `{t}` is no #[test] fn")),
                Some(ks) if !ks.iter().any(|k| reaches(k)) => out.push(format!(
                    "{CHECKS}: {id}: `{t}` is in {}, which `{run}` doesn't test",
                    ks.iter().cloned().collect::<Vec<_>>().join(", ")
                )),
                Some(_) => {}
            }
        }
    }
    out
}

pub fn check(root: &Path) -> Vec<String> {
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap_or_default();
    let mut out = errors(&read(CHECKS), &read(REQUIREMENTS), &read(AGENTS));
    out.extend(run_errors(&read(CHECKS), &test_fns(root)));
    out.extend(grid_errors(&read(TESTING), &read(CHECKS)));
    out.extend(unproven(
        &read(CHECKS),
        &read(REQUIREMENTS),
        &read(COMPONENTS),
        2,
        false,
    ));
    out
}

/// Phase `n`'s requirements whose checks are not all built: what blocks the phase's exit.
pub fn phase_unproven(root: &Path, n: u8) -> Vec<String> {
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap_or_default();
    unproven(
        &read(CHECKS),
        &read(REQUIREMENTS),
        &read(COMPONENTS),
        n,
        true,
    )
}

/// The checks `plan/next/checks.toml` gives to `step` that are not built: each blocks the
/// step's exit.
pub fn step_unbuilt(root: &Path, step: &str) -> Vec<String> {
    let text = std::fs::read_to_string(root.join(CHECKS)).unwrap_or_default();
    (checks(&text).iter())
        .filter(|c| field(c, "step") == Some(step) && field(c, "built") != Some("true"))
        .map(|c| format!("{CHECKS}: {} not built", field(c, "id").unwrap_or("?")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHECKS_OK: &str = "[[check]]\nid = \"a.b\"\nstep = \"p1.3\"\ntier = \"commit\"\noracle = \"x\"\nbuilt = true\n";

    #[test]
    fn a_check_names_tests_its_run_reaches() {
        let found: BTreeMap<String, BTreeSet<String>> =
            [("in_lib", "cpl-cases"), ("in_bin", "cpl-cases-bin")]
                .into_iter()
                .map(|(t, k)| (t.to_string(), BTreeSet::from([k.to_string()])))
                .collect();
        let check = |run: &str, tests: &str| {
            let t = format!("{CHECKS_OK}run = \"{run}\"\ntests = \"{tests}\"\n");
            run_errors(&t, &found)
        };
        assert_eq!(
            check("cargo xtask test --all", "in_lib"),
            Vec::<String>::new()
        );
        let both = "cargo xtask test --all && cargo nextest run --profile gate -p cpl-cases-bin";
        assert_eq!(check(both, "in_lib, in_bin"), Vec::<String>::new());
        let errs =
            |e: Vec<String>, has: &str| assert!(e.iter().any(|m| m.contains(has)), "{has}: {e:?}");
        errs(check("cargo xtask test --all", "in_bin"), "doesn't test");
        errs(check("cargo xtask test --all", "gone"), "no #[test] fn");
        errs(check("cargo xtask test --all", ""), "name the check's");
        errs(
            check("cargo xtask test --all, kind(bin)", "in_bin"),
            "no test command",
        );
        errs(
            check("python3 scripts/test_map.py --ci main", "gone"),
            "no #[test] fn",
        );
        errs(check("cargo xtask arch", "in_lib"), "runs none");
        let cargo = "cargo test -p cpl-cases-bin --test t -- --exact in_bin_${{ matrix.shard }}";
        assert_eq!(check(cargo, "in_bin"), Vec::<String>::new());
        errs(check(cargo, "in_lib"), "doesn't test");
        errs(
            check("cargo test -- -p cpl-cases-bin", "in_bin"),
            "doesn't test",
        );
    }

    #[test]
    fn every_cited_check_exists_and_every_rule_names_one() {
        let agents = "# A\n## Rules\n- one thing [check: a.b]\n## Next\n- not a rule\n";
        assert_eq!(
            errors(CHECKS_OK, "check = \"a.b\"\ncheck = \"\"\n", agents),
            Vec::<String>::new()
        );
        let bad = errors(
            CHECKS_OK,
            "check = \"a.b, c.d\"\n",
            "## Rules\n- loose\n- x [check: e.f]\n",
        );
        assert_eq!(bad.len(), 3, "{bad:?}");
        assert!(errors("[[check]]\nid = \"z\"\n", "", agents)
            .iter()
            .any(|e| e.contains("no `step`")));
    }

    #[test]
    fn every_grid_row_names_a_known_check() {
        let doc = "## 1. M\n| Id | x | Check |\n## 2. Grid\n### 2.1 A\n\
                   | Failure | Test | Check |\n|---|---|---|\n| f | t | a.b |\n| g | t | — |\n\
                   ## 3. S\n| h | t | zz |\n";
        assert_eq!(grid_errors(doc, CHECKS_OK), Vec::<String>::new());
        let bad = doc.replace("| g | t | — |", "| g | t | c.d |\n| k | t | |");
        assert_eq!(grid_errors(&bad, CHECKS_OK).len(), 2);
        let no_col = "## 2. G\n| Failure | Test |\n| f | a.b |\n## 3.";
        assert_eq!(grid_errors(no_col, CHECKS_OK).len(), 1);
    }

    #[test]
    fn a_phase_requirement_needs_built_checks_by_its_exit() {
        let checks = "[[check]]\nid = \"a\"\nbuilt = true\n[[check]]\nid = \"b\"\nbuilt = false\n";
        let reqs = "[[req]]\nid = \"r1\"\ncheck = \"a, b\"\ncomponent = \"ir\"\n\
                    [[req]]\nid = \"r2\"\ncheck = \"\"\ncomponent = \"api\"\n\
                    [[req]]\nid = \"r3\"\ncheck = \"\"\ncomponent = \"fmt\"\n";
        let comps = "[x]\nir = 9\n[phase]\nir = 1\napi = 2\nfmt = 4\n[other]\n";
        assert_eq!(
            unproven(checks, reqs, comps, 1, false),
            Vec::<String>::new()
        );
        assert_eq!(unproven(checks, reqs, comps, 1, true).len(), 1);
        assert_eq!(unproven(checks, reqs, comps, 2, false).len(), 1);
    }
}
