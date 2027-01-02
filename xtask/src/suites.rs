//! `tests/suites.toml`, the one list of suites (check suite.declared): every integration-test
//! file, test script and workflow belongs to a suite, and every suite is whole.
use std::collections::BTreeSet;
use std::path::Path;

pub const SUITES: &str = "tests/suites.toml";

/// Keep dependency analysis in one place. Python's standard library reads the
/// nextest JSON, suite TOML and JUnit reports without making xtask depend on them.
pub fn inventory(root: &Path, args: &[String]) -> bool {
    let mut cmd = std::process::Command::new("python3");
    cmd.current_dir(root).arg("scripts/test_map.py").args(args);
    if args.iter().any(|a| {
        matches!(
            a.as_str(),
            "--check-models" | "--check-editor" | "--check-rejected-ports"
        )
    }) {
        for file in crate::check::changed(root) {
            cmd.arg("--changed").arg(file);
        }
    } else if args.iter().any(|a| a == "--suggest") {
        let files = crate::check::with_includers(root, crate::check::changed(root));
        for (id, _) in reached(root, &files) {
            cmd.arg("--reached").arg(id);
        }
        for file in &files {
            cmd.arg("--changed").arg(file);
        }
        for name in crate::check::affected(root, &files) {
            cmd.arg("--affected").arg(name);
        }
    }
    cmd.status().is_ok_and(|s| s.success())
}
const FIELDS: [&str; 7] = [
    "id",
    "component",
    "tier",
    "budget_s",
    "reqs",
    "cmd",
    "files",
];
const TIERS: [&str; 5] = ["H", "F", "C", "N", "S"];

/// Whether `path` matches `glob`: `*` stays inside one segment, `**` spans any.
pub fn matches(glob: &str, path: &str) -> bool {
    fn go(g: &[u8], p: &[u8]) -> bool {
        match g {
            [] => p.is_empty(),
            [b'*', b'*', rest @ ..] => (0..=p.len()).any(|i| go(rest, &p[i..])),
            [b'*', rest @ ..] => (0..=p.len())
                .take_while(|&i| i == 0 || p[i - 1] != b'/')
                .any(|i| go(rest, &p[i..])),
            [c, rest @ ..] => p.first() == Some(c) && go(rest, &p[1..]),
        }
    }
    go(glob.as_bytes(), path.as_bytes())
}

/// `[[suite]]` tables as `key -> raw value` lists.
fn tables(text: &str) -> Vec<Vec<(String, String)>> {
    let mut out: Vec<Vec<(String, String)>> = Vec::new();
    for line in text.lines().map(str::trim) {
        if line == "[[suite]]" {
            out.push(Vec::new());
        } else if let (Some(t), Some((k, v))) = (out.last_mut(), line.split_once(" = ")) {
            t.push((k.trim().into(), v.trim().into()));
        }
    }
    out
}

fn strings(list: &str) -> Vec<String> {
    (list.trim_matches(['[', ']']).split(','))
        .map(|s| s.trim().trim_matches('"').to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// The suites `land --list` suggests for a change to `files` (plan/next/architecture.md 7.1): every C, S or F
/// suite one of whose `files` or `reach` globs they touch, or whose `packages` include a crate they reach
/// (`check::affected`). Each is `(id, command)`: its `land` command when it names one (a
/// cheaper form of a long suite), else its `cmd`.
pub fn reached(root: &Path, files: &BTreeSet<String>) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(root.join(SUITES)).unwrap_or_default();
    let mut crates = crate::check::affected(root, files);
    // Tools over a reached crate too: CI runs their suites on every push.
    let all = crate::ws::crates(root);
    loop {
        let more: Vec<String> = (all.values())
            .filter(|c| !crates.contains(&c.name))
            .filter(|c| c.deps.iter().chain(&c.dev_deps).any(|d| crates.contains(d)))
            .map(|c| c.name.clone())
            .collect();
        if more.is_empty() {
            break;
        }
        crates.extend(more);
    }
    let mut named = BTreeSet::new();
    let mut out = Vec::new();
    for t in tables(&text) {
        let get = |k: &str| {
            t.iter()
                .find(|(f, _)| f == k)
                .map(|(_, v)| v.trim_matches('"'))
        };
        let (id, cmd) = (get("id").unwrap_or("?"), get("cmd").unwrap_or_default());
        if !matches!(get("tier"), Some("C" | "S" | "F")) {
            continue;
        }
        let list = |k: &str| strings(t.iter().find(|(f, _)| f == k).map_or("", |(_, v)| v));
        let globs = [list("files"), list("reach")].concat();
        let touched = files.iter().any(|f| globs.iter().any(|g| matches(g, f)));
        let packages = list("packages");
        if touched || packages.iter().any(|p| crates.contains(p)) {
            named.extend(packages);
            out.push((id.to_string(), get("land").unwrap_or(cmd).to_string()));
        }
    }
    // Their own tests, which CI's `cargo xtask test --all` runs, for crates no suite tests.
    let unit: Vec<&str> = (crates.iter().map(String::as_str))
        .filter(|c| crate::check::all_tested(c) && !named.contains(*c))
        .collect();
    if !unit.is_empty() {
        out.insert(
            0,
            (
                "unit".into(),
                format!("cargo xtask test {}", unit.join(" ")),
            ),
        );
    }
    out
}

/// What is wrong with `text`, given the repository's files (relative paths), the files that must
/// belong to a suite, and the components a suite may name.
pub fn errors(
    text: &str,
    files: &[String],
    owed: &[String],
    components: &BTreeSet<String>,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut ids = BTreeSet::new();
    let mut globs = Vec::new();
    for t in tables(text) {
        let get = |k: &str| t.iter().find(|(f, _)| f == k).map(|(_, v)| v.as_str());
        let id = get("id").unwrap_or("?").trim_matches('"').to_string();
        let at = format!("{SUITES}: suite {id}");
        for k in FIELDS.iter().filter(|k| get(k).is_none()) {
            out.push(format!("{at}: no `{k}`"));
        }
        if !ids.insert(id.clone()) {
            out.push(format!("{at}: id twice"));
        }
        let tier = get("tier").unwrap_or_default().trim_matches('"');
        if !TIERS.contains(&tier) {
            out.push(format!("{at}: tier {tier:?} is not H, F, C, S or N"));
        }
        if get("budget_s")
            .and_then(|b| b.parse::<u32>().ok())
            .is_none_or(|b| b == 0)
        {
            out.push(format!("{at}: `budget_s` is no positive number of seconds"));
        }
        let comp = get("component").unwrap_or_default().trim_matches('"');
        if comp != "old" && !components.contains(comp) {
            out.push(format!(
                "{at}: component {comp:?} is no architecture.md contract"
            ));
        }
        for g in strings(get("files").unwrap_or_default()) {
            if !files.iter().any(|f| matches(&g, f)) {
                out.push(format!("{at}: `{g}` matches no file"));
            }
            globs.push(g);
        }
    }
    for f in owed.iter().filter(|f| !globs.iter().any(|g| matches(g, f))) {
        out.push(format!("{SUITES}: {f} is in no suite's `files`"));
    }
    out
}

/// `cargo xtask slowest JUNIT..`: a suite's wall time and its 10 slowest tests, from nextest
/// JUnit files, as Markdown (suite.declared). CI appends it to the job summary.
pub fn slowest_main(args: &[String]) -> bool {
    let texts: Vec<String> = (args.iter())
        .filter_map(|p| std::fs::read_to_string(p).ok())
        .collect();
    if texts.is_empty() {
        eprintln!("slowest: no readable JUnit file in {args:?}");
        return false;
    }
    print!(
        "{}",
        slowest(&texts.iter().map(String::as_str).collect::<Vec<_>>(), 10)
    );
    true
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let at = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    tag[at..].split('"').next()
}

/// Total wall time and the `n` slowest test cases over JUnit documents.
pub fn slowest(docs: &[&str], n: usize) -> String {
    let (mut wall, mut cases) = (0.0, Vec::new());
    for doc in docs {
        for tag in doc.split('<').skip(1) {
            let secs = |t| {
                attr(t, "time")
                    .and_then(|v| v.parse::<f64>().ok())
                    .unwrap_or(0.0)
            };
            if tag.starts_with("testsuites ") {
                wall += secs(tag);
            } else if tag.starts_with("testcase ") {
                let name = format!(
                    "{} {}",
                    attr(tag, "classname").unwrap_or(""),
                    attr(tag, "name").unwrap_or("")
                );
                cases.push((secs(tag), name));
            }
        }
    }
    cases.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut out = format!("wall {wall:.1}s, {} tests; slowest:\n", cases.len());
    for (t, name) in cases.iter().take(n) {
        out += &format!("- {t:.1}s {name}\n");
    }
    out
}

pub fn check(root: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(root.join(SUITES)).unwrap_or_default();
    let Some(listed) = crate::output(
        root,
        "git",
        &["ls-files", "--cached", "--others", "--exclude-standard"],
    ) else {
        return vec![format!("{SUITES}: git ls-files failed")];
    };
    let files: Vec<String> = listed.lines().map(String::from).collect();
    let owe = [
        "crates/*/tests/*.rs",
        "xtask/tests/*.rs",
        "scripts/test_*.py",
        ".github/workflows/*.yml",
    ];
    let owed: Vec<String> = files
        .iter()
        .filter(|f| owe.iter().any(|g| matches(g, f)))
        .cloned()
        .collect();
    let doc =
        std::fs::read_to_string(root.join(crate::contracts::ARCHITECTURE)).unwrap_or_default();
    let components = crate::contracts::parse(&doc, &BTreeSet::new())
        .may_use
        .into_keys()
        .collect();
    let mut out = errors(&text, &files, &owed, &components);
    out.extend(stale_filters(root, &files));
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap_or_default();
    let flows = Flows {
        ci: &read(CI),
        site: &read(SITE),
        nightly: &read(NIGHTLY),
    };
    out.extend(unreached(&text, &flows));
    let runners = Runners {
        commit: &read(HOOK),
        blocking: flows.ci,
        nightly: flows.nightly,
        exit: &read(EXIT),
    };
    out.extend(unrun(&read(crate::links::CHECKS), &runners, None));
    out
}

/// [`unrun`] for the checks `step` builds, read from the checkout (p*'s exit).
pub fn step_unrun(root: &Path, step: &str) -> Vec<String> {
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap_or_default();
    let runners = Runners {
        commit: &read(HOOK),
        blocking: &read(CI),
        nightly: &read(NIGHTLY),
        exit: &read(EXIT),
    };
    unrun(&read(crate::links::CHECKS), &runners, Some(step))
}

const HOOK: &str = ".githooks/pre-commit";
const EXIT: &str = "xtask/src/exit.rs";

/// What runs each tier's checks: the commit hook, the two workflows, and `cargo xtask step
/// exit`'s source. `local` checks are run by hand and have no runner.
pub struct Runners<'a> {
    pub commit: &'a str,
    pub blocking: &'a str,
    pub nightly: &'a str,
    pub exit: &'a str,
}

/// Each built check its tier's runner never runs: it names no `run`, or a `run` command the
/// runner's text doesn't contain (whitespace folded, so a YAML `>-` block still matches) on a
/// line that can fail; with `step`, only the checks that step builds.
pub fn unrun(checks: &str, runners: &Runners, step: Option<&str>) -> Vec<String> {
    let fold = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = Vec::new();
    for c in crate::links::tables(checks, "[[check]]") {
        let get = |k: &str| crate::links::field(&c, k);
        if get("built") != Some("true") || step.is_some_and(|s| get("step") != Some(s)) {
            continue;
        }
        let (id, tier) = (get("id").unwrap_or("?"), get("tier").unwrap_or("?"));
        let (runner, name) = match tier {
            "commit" => (runners.commit, HOOK),
            "blocking" => (runners.blocking, CI),
            "nightly" => (runners.nightly, NIGHTLY),
            "exit" => (runners.exit, EXIT),
            "local" => ("", ""),
            _ => {
                out.push(format!("{}: check {id} has tier `{tier}`; tiers are commit, blocking, nightly, exit, local", crate::links::CHECKS));
                continue;
            }
        };
        let Some(run) = get("run").filter(|r| !r.trim().is_empty()) else {
            out.push(format!(
                "{}: check {id} is built but names no `run`, the command its tier runs (suite.declared)",
                crate::links::CHECKS
            ));
            continue;
        };
        if tier == "local" {
            continue;
        }
        let text = fold(&can_fail(runner));
        for cmd in (run.split("&&").map(str::trim)).filter(|r| !text.contains(&fold(r))) {
            out.push(format!(
                "{}: check {id} is tier {tier} but {name} never runs `{cmd}`; run it there, or give its true tier or `built = false` (suite.declared)",
                crate::links::CHECKS
            ));
        }
    }
    out
}

/// `runner` without the lines whose failure is swallowed (`|| true`): a check run there
/// never fails, so it is not run as a check.
fn can_fail(runner: &str) -> String {
    (runner.lines())
        .filter(|l| !l.trim_end().ends_with("|| true"))
        .map(|l| format!("{l}\n"))
        .collect()
}

const CI: &str = ".github/workflows/ci.yml";
const NIGHTLY: &str = ".github/workflows/nightly.yml";

const SITE: &str = ".github/workflows/site-checks.yml";

pub struct Flows<'a> {
    pub ci: &'a str,
    pub site: &'a str,
    pub nightly: &'a str,
}

/// Script commands have explicit schedules. Rust packages use the executable
/// nextest audit, which also checks the names in checks.toml against discovery.
pub fn unreached(text: &str, flows: &Flows) -> Vec<String> {
    let mut out = Vec::new();
    for t in tables(text) {
        let get = |k: &str| {
            t.iter()
                .find(|(f, _)| f == k)
                .map(|(_, v)| v.trim_matches('"'))
        };
        let (id, tier, cmd) = (
            get("id").unwrap_or("?"),
            get("tier"),
            get("cmd").unwrap_or(""),
        );
        let named = |flow: &str| flow.contains(get("ci").unwrap_or(cmd));
        let in_ci = if get("packages").is_some() && get("ci").is_none() {
            flows
                .ci
                .contains("python3 scripts/test_map.py --audit --archive-dir .")
                && flows
                    .ci
                    .contains("python3 scripts/test_map.py --ci main --group")
        } else {
            named(flows.ci)
        };
        let (ok, flow) = match tier {
            Some("C") => (in_ci, CI),
            Some("S") => (named(flows.site), SITE),
            Some("N") => (in_ci || named(flows.nightly), NIGHTLY),
            _ => continue,
        };
        if !ok {
            out.push(format!(
                "{SUITES}: suite {id} is tier {} but {flow} never runs `{cmd}`; run it there, or give its true tier (suite.declared)",
                tier.unwrap_or("?")
            ));
        }
    }
    out
}

/// Each `test(=NAME)` in `.config/nextest.toml` that names no `fn NAME` in a test file: an
/// override that silently stopped applying (the conform shards' timeout named a renamed test).
fn stale_filters(root: &Path, files: &[String]) -> Vec<String> {
    let config = std::fs::read_to_string(root.join(".config/nextest.toml")).unwrap_or_default();
    let code: String = (files.iter())
        .filter(|f| f.ends_with(".rs"))
        .filter_map(|f| std::fs::read_to_string(root.join(f)).ok())
        .collect();
    named_tests(&config)
        .into_iter()
        .filter(|n| !code.contains(&format!("fn {n}(")))
        .map(|n| format!(".config/nextest.toml: test(={n}) names no test fn; fix the filter"))
        .collect()
}

fn named_tests(config: &str) -> BTreeSet<&str> {
    (config.split("test(=").skip(1))
        .filter_map(|rest| rest.split(')').next())
        .filter_map(|path| path.rsplit("::").next())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn land_runs_the_suites_a_change_reaches() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let ids = |files: &[&str]| {
            let files = files.iter().map(|f| f.to_string()).collect();
            (reached(root, &files).into_iter())
                .map(|(id, cmd)| format!("{id}: {cmd}"))
                .collect::<Vec<_>>()
        };
        let check = ids(&["crates/cpl-check/src/place.rs"]);
        for path in [
            "tests/mutations.toml",
            "tests/quality/rules.tsv",
            "crates/cpl-check/src/oblige.rs",
            "crates/cpl-diag/src/registry.rs",
        ] {
            assert!(
                ids(&[path]).iter().any(|s| s.starts_with("diag.rules:")),
                "{path}"
            );
        }
        let std_clean = "std.clean: cargo nextest run -p cpl-cases-bin --test std_clean";
        for path in ["std/graph.cp", "crates/cpl-own/src/check/moves.rs"] {
            assert!(ids(&[path]).iter().any(|s| s == std_clean), "{path}");
        }
        for want in [
            std_clean,
            "cases.conformance: cargo xtask cases --changed",
            "cpl-driver.tests: cargo nextest run -p cpl-driver",
        ] {
            assert!(check.contains(&want.to_string()), "{check:?}");
        }
        assert!(
            check.iter().any(|s| s.starts_with("cpl-cases-bin.tests:")),
            "{check:?}"
        );
        assert!(!check.iter().any(|s| s.starts_with("site.")), "{check:?}");
        assert_eq!(
            ids(&["web/lib/a.test.ts"]),
            ["site.unit: pnpm --dir web test"]
        );
        assert_eq!(
            ids(&["README.md"]),
            ["cpl-fmt.docs: cargo nextest run -p cpl-fmt --lib docs_tests"]
        );
        assert!(ids(&["plan/README.md"]).is_empty());
        assert_eq!(
            ids(&["xtask/src/land.rs"]),
            ["unit: cargo xtask test xtask"]
        );
        let unit = check.iter().find(|s| s.starts_with("unit: ")).unwrap();
        assert!(
            unit.contains(" cpl-check") && !unit.contains("cpl-driver"),
            "{unit}"
        );
    }

    #[test]
    fn nextest_filters_name_tests() {
        let config = "filter = 'test(=a_b) | test(/^x/) & test(=module::c)'";
        assert_eq!(named_tests(config), BTreeSet::from(["a_b", "c"]));
    }

    #[test]
    fn globs_and_the_registry() {
        assert!(matches("crates/*/tests/*.rs", "crates/a/tests/b.rs"));
        assert!(!matches(
            "crates/*/tests/*.rs",
            "crates/a/tests/support/b.rs"
        ));
        assert!(matches("spec/**", "spec/a/b/c.cp"));
        let files = ["a/t.rs".to_string(), "b/u.rs".to_string()];
        let comps = BTreeSet::from(["cli".to_string()]);
        let ok = "[[suite]]\nid = \"a\"\ncomponent = \"cli\"\ntier = \"C\"\nbudget_s = 9\nreqs = []\ncmd = \"x\"\nfiles = [\"a/*.rs\"]\n";
        assert_eq!(
            errors(ok, &files, &files[..1], &comps),
            Vec::<String>::new()
        );
        let e = errors(
            &ok.replace("\"C\"", "\"Z\"").replace("a/*", "c/*"),
            &files,
            &files,
            &comps,
        );
        assert_eq!(e.len(), 4, "{e:?}");
    }

    #[test]
    fn a_suite_its_workflow_never_runs_is_named() {
        let suite = |id: &str, tier: &str, cmd: &str| {
            format!("[[suite]]\nid = \"{id}\"\ntier = \"{tier}\"\ncmd = \"{cmd}\"\n")
        };
        let text = [
            suite("next", "C", "cargo nextest run -p cpl-driver"),
            suite("named", "C", "python3 x.py"),
            suite("old", "C", "cargo nextest run -p cpl-old"),
            suite("old-nightly", "N", "cargo nextest run -p cpl-old"),
            suite("lost", "N", "node y.mjs"),
        ]
        .concat();

        let flows = Flows {
            ci: "run: cargo nextest run -p cpl-driver\nrun: python3 x.py\n",
            nightly: "",
            site: "",
        };
        let e = unreached(&text, &flows);
        assert_eq!(e.len(), 3, "{e:?}");
        assert!(e[0].contains("suite old is tier C"));
        assert!(
            e[1].contains("suite old-nightly is tier N") && e[2].contains("suite lost is tier N")
        );
    }

    #[test]
    fn a_built_check_its_tier_never_runs_is_named() {
        let check = |id: &str, tier: &str, built: bool, run: Option<&str>| {
            let run = run.map(|r| format!("run = \"{r}\"\n")).unwrap_or_default();
            format!("[[check]]\nid = \"{id}\"\ntier = \"{tier}\"\nbuilt = {built}\n{run}")
        };
        let text = [
            check("hooked", "commit", true, Some("cargo xtask arch")),
            check(
                "folded",
                "blocking",
                true,
                Some("cargo nextest run -p a -p b"),
            ),
            check("lost", "blocking", true, Some("cargo xtask gone")),
            check("half", "nightly", true, Some("x --one && x --two")) + "step = \"p0\"\n",
            check("bare", "nightly", true, None),
            check("unbuilt", "blocking", false, None),
            check("by-hand", "local", true, Some("anything")),
            check("swallowed", "blocking", true, Some("cargo xtask bench")),
            check("exit", "exit", true, Some("coverage::rules")),
        ]
        .concat();
        let runners = Runners {
            commit: "cargo xtask arch\n",
            blocking:
                "run: >-\n  cargo nextest run\n  -p a -p b\nrun: cargo xtask bench >> s || true\n",
            nightly: "run: x --one\n",
            exit: "out.extend(coverage::rules(root))",
        };
        let e = unrun(&text, &runners, None);
        assert_eq!(e.len(), 4, "{e:?}");
        assert!(e[0].contains("check lost is tier blocking") && e[0].contains("cargo xtask gone"));
        assert!(e[1].contains("check half") && e[1].contains("`x --two`"));
        assert!(e[2].contains("check bare is built but names no `run`"));
        assert!(e[3].contains("check swallowed") && e[3].contains("`cargo xtask bench`"));
        let half = unrun(&text, &runners, Some("p0"));
        assert!(
            half.len() == 1 && half[0].contains("check half"),
            "{half:?}"
        );
    }

    #[test]
    fn slowest_reads_wall_and_cases() {
        let doc = "<?xml?><testsuites name=\"n\" tests=\"2\" time=\"3.5\"><testsuite name=\"s\">\
                   <testcase name=\"a\" classname=\"c\" time=\"0.5\"/>\
                   <testcase name=\"b\" classname=\"c\" time=\"2.0\"></testcase></testsuite></testsuites>";
        assert_eq!(
            slowest(&[doc], 1),
            "wall 3.5s, 2 tests; slowest:\n- 2.0s c b\n"
        );
    }
}
