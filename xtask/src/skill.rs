//! The debugging skill names only commands, flags and log topics that exist, so an agent that
//! follows it never hits a missing tool (check signals.agent, plan/next/design/signals.md 1a).
use std::collections::BTreeSet;
use std::path::Path;

const SKILL: &str = ".agents/skills/debugging/SKILL.md";
const XTASK: &str = "xtask/src";
const CLI: &str = "crates/cpl-cases-bin/src/bin/cpl-next";
/// `xtask cases|why|health|diags` pass their flags through to `cpl-cases`, which reads them.
const CASES: &str = "crates/cpl-cases/src/bin";
/// `reduce` and `shows` read their finding flags through `cpl_cases::shows`.
const SHOWS: &str = "crates/cpl-cases/src/shows.rs";
const TOPICS: &str = "crates/cpl-next-base/src/log.rs";

pub fn check(root: &Path) -> Vec<String> {
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap_or_default();
    let mut code = String::new();
    for dir in [XTASK, CLI, CASES] {
        let mut files: Vec<_> = std::fs::read_dir(root.join(dir))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect();
        files.sort();
        for f in files {
            code += &std::fs::read_to_string(f).unwrap_or_default();
        }
    }
    code += &read(SHOWS);
    errors(&read(SKILL), &code, &read(TOPICS))
}

/// What `skill` names that `code` (xtask, the `cpl-next` CLI and `cpl-cases`) or the topic table
/// lacks.
fn errors(skill: &str, code: &str, topics: &str) -> Vec<String> {
    let mut out = Vec::new();
    let words: Vec<&str> = skill
        .split(|c: char| c.is_whitespace() || "`(),.;:".contains(c))
        .filter(|w| !w.is_empty())
        .collect();
    for w in words.windows(3) {
        if w[0] == "cargo" && w[1] == "xtask" && !code.contains(&format!("Some(\"{}\")", w[2])) {
            out.push(format!(
                "{SKILL}: `cargo xtask {}` is no command (signals.agent)",
                w[2]
            ));
        }
    }
    let flags: BTreeSet<&str> = words
        .iter()
        .map(|w| w.split(['=', '[']).next().unwrap_or(w))
        .filter(|w| {
            w.strip_prefix("--")
                .is_some_and(|f| f.starts_with(|c: char| c.is_ascii_lowercase()))
        })
        .collect();
    for f in flags {
        if !code.contains(&format!("\"{f}\"")) {
            out.push(format!(
                "{SKILL}: flag `{f}` is not read by xtask, cpl-next or cpl-cases (signals.agent)"
            ));
        }
    }
    let known: BTreeSet<&str> = topics
        .lines()
        .filter_map(|l| {
            l.split_once(" = \"")?
                .1
                .split_once("\", \"")
                .map(|(n, _)| n)
        })
        .chain(["all"])
        .collect();
    let listed = (skill.split_once("Topics: ")).map(|(_, t)| t.split_once('.').map_or(t, |p| p.0));
    let listed: BTreeSet<&str> = (listed.into_iter())
        .flat_map(|t| t.split(','))
        .map(|s| s.trim().trim_start_matches("or ").trim_matches('`'))
        .filter(|s| !s.is_empty())
        .collect();
    if listed != known {
        out.push(format!(
            "{SKILL}: its topic list {listed:?} is not the log table's {known:?} (signals.agent)"
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::errors;

    const TOPICS: &str = "    Query = \"query\", \"each query\";\n    Own = \"own\", \"lends\";\n";
    const CODE: &str = "Some(\"run\") => x, \"--log\"";

    #[test]
    fn a_true_skill_passes() {
        let skill = "Run `cargo xtask run FILE --log own`.\nTopics: query, own, or `all`.";
        assert_eq!(errors(skill, CODE, TOPICS), Vec::<String>::new());
    }

    #[test]
    fn a_missing_command_flag_or_topic_is_named() {
        let skill = "`cargo xtask why CASE --limit 5`\nTopics: query.";
        let got = errors(skill, CODE, TOPICS).join("\n");
        assert!(got.contains("cargo xtask why"), "{got}");
        assert!(got.contains("--limit"), "{got}");
        assert!(got.contains("topic list"), "{got}");
    }
}
