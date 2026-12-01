//! Two p1.2 facts arch ratchets (checks case.conformance and case.agree): spec rules no case
//! cites (`rule-uncovered`), and cases whose interpreter and engine verdicts differ in
//! `tests/status.tsv` (`engine-disagree`). A rule is defined in `spec/core/**.md` as
//! `(R01.7.6)`; a case cites it on a `// rule:` line of its leading comment. And p1.7's
//! `case.ownership-rules`: every chapter 5 rule has an accept case and a reject case of its own.
use std::collections::BTreeSet;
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

/// The key `tests/status.tsv` gives case `p`: its path under `spec/conformance`, or `next/`
/// and its name for a driver program.
fn status_key(root: &Path, p: &Path) -> String {
    match p.strip_prefix(root.join(CASE_DIRS[0])) {
        Ok(rel) => rel.to_string_lossy().into_owned(),
        Err(_) => format!(
            "next/{}",
            p.file_name().unwrap_or_default().to_string_lossy()
        ),
    }
}

/// p1.7's `case.ownership-rules` over `doc` (spec chapter 5), `cases` (each case's status key
/// and text) and `status`: each rule chapter 5 defines lacking a passing accept case citing it,
/// or, unless it only permits (`, permits`), a passing reject case (`// expect: E...`) citing
/// it alone, so that the case's one error is that rule's. A case passes when its `check next`
/// and `run interp` rows are all `pass`.
pub fn ownership_gaps(doc: &str, cases: &[(String, String)], status: &str) -> Vec<String> {
    let mut rows: std::collections::BTreeMap<&str, Vec<&str>> = Default::default();
    for l in status.lines().skip(1) {
        if let [case, _, "next" | "interp", verdict, ..] = l.split('\t').collect::<Vec<_>>()[..] {
            rows.entry(case).or_default().push(verdict);
        }
    }
    let passes = |c: &str| rows.get(c).is_some_and(|v| v.iter().all(|v| *v == "pass"));
    let (mut accept, mut reject) = (BTreeSet::new(), BTreeSet::new());
    for (_, text) in cases.iter().filter(|(k, _)| passes(k)) {
        let rules = cited(text);
        if !text.starts_with("// expect: E") {
            accept.extend(rules);
        } else if rules.len() == 1 {
            reject.extend(rules);
        }
    }
    let mut out = Vec::new();
    for id in defined(doc) {
        if !accept.contains(&id) {
            out.push(format!("R{id}: no passing accept case cites it"));
        }
        if !doc.contains(&format!("(R{id}, permits)")) && !reject.contains(&id) {
            out.push(format!("R{id}: no passing reject case cites it alone"));
        }
    }
    out
}

pub fn ownership_rules(root: &Path) -> Vec<String> {
    let read = |p: &Path| std::fs::read_to_string(p).unwrap_or_default();
    let mut paths = Vec::new();
    CASE_DIRS
        .iter()
        .for_each(|d| walk(&root.join(d), "cp", &mut paths));
    let cases: Vec<(String, String)> = (paths.iter())
        .map(|p| (status_key(root, p), read(p)))
        .collect();
    let doc = read(&root.join("spec/core/05-ownership.md"));
    ownership_gaps(&doc, &cases, &read(&root.join(STATUS)))
}

/// Cases another engine runs apart from the interpreter. A `run engine` or `run canonical` row
/// is judged against the interpreter's own run, not the expectation: `pass` means equal exit,
/// stdout and stderr (so the same first trap code), and `split` means they differ.
pub fn disagreements(status: &str) -> Vec<String> {
    let split = |l: &&str| {
        matches!(
            l.split('\t').collect::<Vec<_>>()[..],
            [_, "run", "engine" | "canonical", "split", ..]
        )
    };
    let cases: BTreeSet<&str> = (status.lines().skip(1).filter(split))
        .filter_map(|l| l.split('\t').next())
        .collect();
    cases.into_iter().map(String::from).collect()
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
        let status = "h\na\trun\tinterp\tpass\t\na\trun\tengine\tsplit\tengine: exit\n\
                      b\trun\tinterp\twrong-output\t\nb\trun\tengine\tpass\t\n\
                      c\trun\tcanonical\tsplit\t\nc\trun\tengine\tsplit\t\nd\trun\tcpp\tsplit\t\n";
        assert_eq!(disagreements(status), ["a", "c"]);
    }

    #[test]
    fn each_ownership_rule_needs_its_own_accept_and_reject_case() {
        let doc = "(R05.1.1) (R05.2.1, permits) (R05.3.1)";
        let case = |k: &str, t: &str| (k.to_string(), t.to_string());
        let cases = [
            case("ok", "// expect: ok\n// rule: 05.1.1 05.2.1 05.3.1\n"),
            case("one", "// expect: E0601\n// rule: 05.1.1\n"),
            case("two", "// expect: E0602\n// rule: 05.3.1 05.1.1\n"),
            case("red", "// expect: E0603\n// rule: 05.3.1\n"),
        ];
        let status = "h\nok\tcheck\tnext\tpass\t\nok\trun\tinterp\tpass\t\nok\trun\tcpp\tsplit\t\n\
                      one\tcheck\tnext\tpass\t\ntwo\tcheck\tnext\tpass\t\nred\tcheck\tnext\twrong-error\t\n";
        assert_eq!(
            ownership_gaps(doc, &cases, status),
            ["R05.3.1: no passing reject case cites it alone"]
        );
        assert_eq!(ownership_gaps(doc, &cases, "h\n").len(), 5);
    }
}
