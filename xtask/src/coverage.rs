//! Two p1.2 facts arch ratchets (checks case.conformance and case.agree): spec rules no case
//! cites (`rule-uncovered`), and cases whose interpreter and engine verdicts differ in
//! `tests/status.tsv` (`engine-disagree`). A rule is defined in `spec/core/**.md` as
//! `(R01.7.6)`; a case cites it on a `// rule:` line of its leading comment.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const CASE_DIRS: [&str; 2] = ["spec/conformance", "crates/cpl-next/tests/programs"];
const STATUS: &str = "tests/status.tsv";

fn walk(dir: &Path, ext: &str, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, ext, out);
        } else if p.extension().is_some_and(|x| x == ext) {
            out.push(p);
        }
    }
}

/// Rule ids `text` defines: `(R` id `)` or `(R` id `, permits)`, an id being a two-digit
/// chapter (optionally lettered) or a lowercase word, then dotted numbers.
pub fn defined(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for (i, _) in text.match_indices("(R") {
        let rest = &text[i + 2..];
        let end = rest.find([')', ',']).unwrap_or(rest.len());
        let id = &rest[..end];
        let mut parts = id.split('.');
        let head = parts.next().unwrap_or("");
        let head_ok = (head.len() >= 2
            && head[..2].bytes().all(|b| b.is_ascii_digit())
            && head.len() <= 3
            && head[2..].bytes().all(|b| b.is_ascii_lowercase()))
            || (!head.is_empty() && head.bytes().all(|b| b.is_ascii_lowercase()));
        let tail: Vec<&str> = parts.collect();
        let tail_ok = !tail.is_empty()
            && tail
                .iter()
                .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
        let closed = rest[end..].starts_with(')') || rest[end..].starts_with(", permits)");
        if head_ok && tail_ok && closed {
            out.insert(id.to_string());
        }
    }
    out
}

/// Rule ids a case's leading `// rule:` lines cite.
pub fn cited(case: &str) -> BTreeSet<String> {
    (case.lines())
        .take_while(|l| l.starts_with("//"))
        .filter_map(|l| l.strip_prefix("// rule:"))
        .flat_map(|ids| {
            ids.split([' ', ','])
                .map(|s| s.trim_start_matches('R').to_string())
        })
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn uncovered(root: &Path) -> Vec<String> {
    let (mut docs, mut cases) = (Vec::new(), Vec::new());
    walk(&root.join("spec/core"), "md", &mut docs);
    CASE_DIRS
        .iter()
        .for_each(|d| walk(&root.join(d), "cp", &mut cases));
    let read = |p: &std::path::PathBuf| std::fs::read_to_string(p).unwrap_or_default();
    let rules: BTreeSet<String> = docs.iter().flat_map(|p| defined(&read(p))).collect();
    let covered: BTreeSet<String> = cases.iter().flat_map(|p| cited(&read(p))).collect();
    rules
        .difference(&covered)
        .map(|r| format!("R{r}"))
        .collect()
}

/// Cases whose `run interp` and `run engine` verdicts differ (an `unbuilt` interpreter row,
/// a case past its depth, is no disagreement).
pub fn disagreements(status: &str) -> Vec<String> {
    let mut by: BTreeMap<&str, (Option<&str>, Option<&str>)> = BTreeMap::new();
    for l in status.lines().skip(1) {
        if let [case, "run", config, verdict, ..] = l.split('\t').collect::<Vec<_>>()[..] {
            let e = by.entry(case).or_default();
            match config {
                "interp" => e.0 = Some(verdict),
                "engine" => e.1 = Some(verdict),
                _ => {}
            }
        }
    }
    (by.into_iter())
        .filter(|(_, (i, e))| matches!((i, e), (Some(i), Some(e)) if *i != "unbuilt" && i != e))
        .map(|(c, _)| c.to_string())
        .collect()
}

pub fn disagreeing(root: &Path) -> Vec<String> {
    disagreements(&std::fs::read_to_string(root.join(STATUS)).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_cases_and_agreement() {
        let doc = "a body (R01.7.6). x (R05.2.4, permits) (Rio.1) (R1.2) (R01.x) (Reads)";
        let ids: Vec<String> = defined(doc).into_iter().collect();
        assert_eq!(ids, ["01.7.6", "05.2.4", "io.1"]);
        assert_eq!(
            cited("// expect: ok\n// rule: 01.7.6 R02.1\nlet x\n// rule: 9.9\n"),
            BTreeSet::from(["01.7.6".to_string(), "02.1".to_string()])
        );
        let status = "h\na\trun\tinterp\tpass\t\na\trun\tengine\twrong-trap\t\n\
                      b\trun\tinterp\tunbuilt\t\nb\trun\tengine\tpass\t\nc\trun\tinterp\tpass\t\n";
        assert_eq!(disagreements(status), ["a"]);
    }
}
