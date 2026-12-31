//! Failure classes as commit trailers (check signals.class-trailer): `cargo xtask commit-msg F`
//! (the commit-msg hook) refuses a `fix` commit with no `Class:` trailer naming a row of
//! plan/next/design/signals.md section 2, and `cargo xtask evidence` tallies the trailers, so a
//! class that keeps coming back with no check that prevents or detects it shows up as a todo.
use crate::signals::quote;
use std::collections::BTreeMap;
use std::path::Path;

const DESIGN: &str = "plan/next/design/signals.md";
/// The trailer of a fix that fits no row yet; seen often enough, it asks for a new row.
const OTHER: &str = "other";
/// A class seen this many times in the window with no built check is a todo.
const TODO_AT: usize = 3;

/// A row of section 2: its class and the checks it lists.
#[derive(Debug, PartialEq)]
struct Class {
    name: String,
    checks: Vec<String>,
}

/// The rows of section 2's table whose first cell is a `` `class` ``.
fn classes(design: &str) -> Vec<Class> {
    let start = design.find("## 2.").unwrap_or(design.len());
    let end = design[start..]
        .find("\n## 3.")
        .map_or(design.len(), |e| start + e);
    (design[start..end].lines())
        .filter_map(|l| {
            let cells: Vec<&str> = l
                .trim()
                .strip_prefix('|')?
                .split('|')
                .map(str::trim)
                .collect();
            let name = cells.first()?.strip_prefix('`')?.strip_suffix('`')?;
            let checks = (cells.get(cells.len().checked_sub(2)?)?.split(','))
                .map(str::trim)
                .filter(|c| !c.is_empty())
                .map(String::from)
                .collect();
            Some(Class {
                name: name.into(),
                checks,
            })
        })
        .collect()
}

/// What is wrong with a commit message, if anything: a `fix` subject needs a `Class:` trailer,
/// and every `Class:` names a section 2 row or `other`.
fn refusal(msg: &str, classes: &[Class]) -> Option<String> {
    let lines: Vec<&str> = (msg.lines()).filter(|l| !l.starts_with('#')).collect();
    let subject = lines.first().copied().unwrap_or("");
    let summary = subject.split_once(": ").map_or(subject, |(_, s)| s);
    let is_fix = matches!(summary.split(' ').next(), Some("fix" | "fixes"));
    let given = trailers(&lines);
    let known = |c: &str| c == OTHER || classes.iter().any(|k| k.name == c);
    if let Some(bad) = given.iter().find(|c| !known(c)) {
        let names: Vec<&str> = classes.iter().map(|c| c.name.as_str()).collect();
        return Some(format!(
            "`Class: {bad}` names no row of {DESIGN} section 2; one of: {}, {OTHER}",
            names.join(", ")
        ));
    }
    (is_fix && given.is_empty()).then(|| {
        format!(
            "a `fix` commit ends with a `Class: <class>` trailer from {DESIGN} section 2 (or `Class: {OTHER}`)"
        )
    })
}

fn trailers(lines: &[&str]) -> Vec<String> {
    (lines.iter())
        .filter_map(|l| l.strip_prefix("Class:"))
        .map(|c| c.trim().to_string())
        .collect()
}

/// `cargo xtask commit-msg FILE`: the commit-msg hook's class check.
pub fn commit_msg_main(root: &Path, args: &[String]) -> bool {
    let [file] = args else {
        eprintln!("usage: cargo xtask commit-msg FILE");
        std::process::exit(2);
    };
    let msg = std::fs::read_to_string(file).unwrap_or_default();
    message_ok(root, &msg)
}

pub fn message_ok(root: &Path, msg: &str) -> bool {
    let subject = msg
        .lines()
        .find(|l| !l.starts_with('#'))
        .unwrap_or_default();
    if !crate::land::subject_ok(root, subject) {
        return false;
    }
    let design = std::fs::read_to_string(root.join(DESIGN)).unwrap_or_default();
    match refusal(msg, &classes(&design)) {
        Some(why) => {
            eprintln!("commit-msg: {why}");
            false
        }
        None => true,
    }
}

/// One record per class with trailers in the window: its count, its checks and whether one is
/// built; `todo` when it needs a check (or, for `other`, a row).
fn tally(
    seen: &BTreeMap<String, usize>,
    classes: &[Class],
    built: &dyn Fn(&str) -> bool,
) -> Vec<String> {
    let mut rows: Vec<(usize, String)> = (seen.iter())
        .map(|(name, &n)| {
            let row = classes.iter().find(|c| &c.name == name);
            let checks: Vec<&str> = (row.iter())
                .flat_map(|c| c.checks.iter().map(String::as_str))
                .collect();
            let checked = checks.iter().any(|c| built(c));
            let known = row.is_some();
            let todo = (n >= TODO_AT && !checked) || (!known && name != OTHER);
            let list: Vec<String> = checks.iter().map(|c| quote(c)).collect();
            let next = match (todo, known) {
                (true, false) => "add a row to plan/next/design/signals.md section 2",
                (true, true) => "build a check that prevents or detects the class",
                (false, _) => "",
            };
            let row = format!(
                "{{\"schema\":\"cpl-evidence/1\",\"class\":{},\"known\":{known},\"commits\":{n},\"checks\":[{}],\"checked\":{checked},\"todo\":{todo},\"next\":{}}}",
                quote(name),
                list.join(","),
                quote(next)
            );
            (n, row)
        })
        .collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    rows.into_iter().map(|(_, r)| r).collect()
}

/// `cargo xtask evidence [--days N]`: the `Class:` trailers of the last N days' commits (30).
pub fn main(root: &Path, args: &[String]) -> bool {
    let days: u32 = match args {
        [] => 30,
        [flag, n] if flag == "--days" => n.parse().unwrap_or_else(|_| usage()),
        _ => usage(),
    };
    let since = format!("--since={days}.days");
    let Some(log) = crate::output(
        root,
        "git",
        &["log", &since, "--format=%(trailers:key=Class,valueonly)"],
    ) else {
        eprintln!("evidence: git log failed");
        return false;
    };
    let mut seen = BTreeMap::new();
    for c in log.lines().map(str::trim).filter(|c| !c.is_empty()) {
        *seen.entry(c.to_string()).or_insert(0) += 1;
    }
    let design = std::fs::read_to_string(root.join(DESIGN)).unwrap_or_default();
    let checks = std::fs::read_to_string(root.join(crate::links::CHECKS)).unwrap_or_default();
    let tables = crate::links::tables(&checks, "[[check]]");
    let built = |id: &str| {
        (tables.iter()).any(|t| {
            crate::links::field(t, "id") == Some(id)
                && crate::links::field(t, "built") == Some("true")
        })
    };
    let tree = crate::output(root, "git", &["describe", "--always", "--dirty"]).unwrap_or_default();
    println!(
        "{{\"schema\":\"cpl-id/1\",\"tree\":{},\"root\":{},\"days\":{days}}}",
        quote(tree.trim()),
        quote(&root.display().to_string())
    );
    let rows = tally(&seen, &classes(&design), &built);
    let todos = rows.iter().filter(|r| r.contains("\"todo\":true")).count();
    for r in &rows {
        println!("{r}");
    }
    println!(
        "{{\"schema\":\"cpl-end/1\",\"records\":{},\"todo\":{todos},\"dropped\":0}}",
        rows.len()
    );
    true
}

fn usage() -> ! {
    eprintln!("usage: cargo xtask evidence [--days N]");
    std::process::exit(2);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn design() -> String {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        std::fs::read_to_string(root.join(DESIGN)).unwrap()
    }

    #[test]
    fn every_class_row_is_read_and_names_checks_that_exist() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let checks = std::fs::read_to_string(root.join(crate::links::CHECKS)).unwrap();
        let ids: Vec<String> = (crate::links::tables(&checks, "[[check]]").iter())
            .filter_map(|t| crate::links::field(t, "id").map(String::from))
            .collect();
        let got = classes(&design());
        assert!(got.len() >= 12, "{got:?}");
        assert!(got.iter().any(|c| c.name == "stale-artifact"));
        for c in &got {
            assert!(!c.checks.is_empty(), "{} lists no check", c.name);
            for k in &c.checks {
                assert!(ids.contains(k), "{}: no check {k}", c.name);
            }
        }
    }

    #[test]
    fn a_fix_needs_a_known_class_and_other_commits_need_none() {
        let cs = classes(&design());
        let fix = "check: fix the alias where path\n\nWhy.\n";
        assert!(refusal(fix, &cs).unwrap().contains("Class:"));
        assert_eq!(
            refusal(&format!("{fix}\nClass: text-decision\n"), &cs),
            None
        );
        assert_eq!(refusal(&format!("{fix}\nClass: other\n"), &cs), None);
        assert!(refusal(&format!("{fix}\nClass: typo\n"), &cs)
            .unwrap()
            .contains("typo"));
        assert_eq!(refusal("tools: add evidence\n", &cs), None);
        assert_eq!(refusal("tools: fixup the prefix tests\n", &cs), None);
        assert!(refusal("tools: add x\n\nClass: nope\n", &cs).is_some());
    }

    #[test]
    fn a_recurring_class_with_no_built_check_is_a_todo() {
        let cs = vec![
            Class {
                name: "a".into(),
                checks: vec!["chk.a".into()],
            },
            Class {
                name: "b".into(),
                checks: vec!["chk.b".into()],
            },
        ];
        let seen = BTreeMap::from([("a".into(), 3), ("b".into(), 5), (OTHER.into(), 3)]);
        let rows = tally(&seen, &cs, &|c| c == "chk.b");
        assert!(rows[0].contains("\"class\":\"b\"") && rows[0].contains("\"todo\":false"));
        assert!(rows[1].contains("\"class\":\"a\"") && rows[1].contains("\"todo\":true"));
        assert!(rows[2].contains("\"class\":\"other\"") && rows[2].contains("add a row"));
        let few = BTreeMap::from([("a".into(), 2), ("gone".into(), 1)]);
        let rows = tally(&few, &cs, &|_| false);
        assert!(rows[0].contains("\"class\":\"a\"") && rows[0].contains("\"todo\":false"));
        assert!(rows[1].contains("\"known\":false") && rows[1].contains("add a row"));
    }
}
