//! The links between the planning files that a machine can hold: every requirement's checks
//! exist in `plan/next/checks.toml`, every check is whole, and every rule `AGENTS.md` states
//! names the check that enforces it (checks req.linked and arch.agents-rules).
use std::collections::BTreeSet;
use std::path::Path;

pub const CHECKS: &str = "plan/next/checks.toml";
const REQUIREMENTS: &str = "plan/next/requirements.toml";
const AGENTS: &str = "AGENTS.md";
const AGENTS_MAX_LINES: usize = 150;
const CHECK_FIELDS: [&str; 5] = ["id", "step", "tier", "oracle", "built"];

/// Each `[[check]]`'s fields, in file order.
fn checks(text: &str) -> Vec<Vec<(String, String)>> {
    let mut out: Vec<Vec<(String, String)>> = Vec::new();
    for line in text.lines().map(str::trim) {
        if line == "[[check]]" {
            out.push(Vec::new());
        } else if let (Some(row), Some((k, v))) = (out.last_mut(), line.split_once('=')) {
            row.push((k.trim().into(), v.trim().trim_matches('"').into()));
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
    let cited = |field: &str| -> Vec<String> {
        field
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect()
    };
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

pub fn check(root: &Path) -> Vec<String> {
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap_or_default();
    errors(&read(CHECKS), &read(REQUIREMENTS), &read(AGENTS))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHECKS_OK: &str = "[[check]]\nid = \"a.b\"\nstep = \"p1.3\"\ntier = \"commit\"\noracle = \"x\"\nbuilt = true\n";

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
}
