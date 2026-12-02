//! Two p1.2 facts arch ratchets (checks case.conformance and case.agree): spec rules no case
//! cites (`rule-uncovered`), and cases whose interpreter and engine verdicts differ in
//! `tests/status.tsv` (`engine-disagree`). A rule is defined in `spec/core/**.md` as
//! `(R01.7.6)`; a case cites it on a `// rule:` line of its leading comment. And p1.7's
//! `case.ownership-rules`: every chapter 5 rule has an accept case and a reject case of its own.
use std::collections::BTreeSet;
use std::path::Path;

const CASE_DIRS: [&str; 2] = ["spec/conformance", "crates/cpl-driver/tests/programs"];
const STATUS: &str = "tests/status.tsv";

fn walk(dir: &Path, ext: &str, out: &mut Vec<std::path::PathBuf>) {
    out.extend(crate::ws::tree(dir, ext, &[]));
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

/// p1.7's shape: ownership decides before link and only lowers after it. No instance walk or
/// summary is left in cpl-own, `own::lower` returns nothing and its files never touch an error
/// list, and every build calls it once.
pub fn own_stages(root: &Path) -> Vec<String> {
    let read = |p: &Path| std::fs::read_to_string(p).unwrap_or_default();
    let src = root.join("crates/cpl-own/src");
    let mut out = Vec::new();
    for gone in ["inst.rs", "inst"] {
        if src.join(gone).exists() {
            out.push(format!("cpl-own/src/{gone}: the instance walk is back"));
        }
    }
    let mut files = Vec::new();
    walk(&src, "rs", &mut files);
    let word = |text: &str, w: &str| {
        (text.match_indices(w)).any(|(i, _)| {
            let ok = |c: Option<char>| !c.is_some_and(|c| c.is_alphanumeric() || c == '_');
            ok(text[..i].chars().next_back()) && ok(text[i + w.len()..].chars().next())
        })
    };
    for f in &files {
        let text = read(f);
        let name = f.strip_prefix(root).unwrap_or(f).display();
        for w in ["Summary", "Sums", "Bound", "Owned", "fns_called", "after"] {
            if word(&text, &format!("struct {w}")) || word(&text, &format!("fn {w}")) {
                out.push(format!("{name}: `{w}` is a post-link ownership summary"));
            }
        }
    }
    let lower = read(&src.join("lower.rs"));
    if !lower.contains("pub fn lower(p: &mut Program) {") {
        out.push(
            "cpl-own/src/lower.rs: `own::lower` must take the program and return nothing".into(),
        );
    }
    for f in ["lower.rs", "pointers.rs", "drops.rs"] {
        let text = read(&src.join(f));
        if word(&text, "errors") || word(&text, "Msg") {
            out.push(format!(
                "cpl-own/src/{f}: lowering rejects; legality belongs to own::check"
            ));
        }
    }
    let driver = read(&root.join("crates/cpl-driver/src/lib.rs"));
    if driver.matches("own::lower(&mut prog)").count() != 1 {
        out.push("cpl-driver/src/lib.rs: `build` must call `own::lower` exactly once".into());
    }
    out
}

/// The callee-edit test (p1.7.7): each `callee-edit/NAME.a.cp` has a twin `NAME.b.cp` that
/// differs only in a callee's body, between `// callee: begin` and `// callee: end`, with the
/// same signature line. Both must pass their one expectation: no caller's verdict moved.
pub fn callee_edits(root: &Path) -> Vec<String> {
    let mut paths = Vec::new();
    walk(
        &root.join(CASE_DIRS[0]).join("callee-edit"),
        "cp",
        &mut paths,
    );
    let read = |p: &Path| std::fs::read_to_string(p).unwrap_or_default();
    let status = read(&root.join(STATUS));
    let passes =
        |k: &str| (status.lines()).any(|l| l.starts_with(&format!("{k}\tcheck\tnext\tpass")));
    let twins: Vec<_> = (paths.iter())
        .filter(|p| p.to_string_lossy().ends_with(".a.cp"))
        .collect();
    let mut out = Vec::new();
    if twins.len() < 4 {
        out.push(format!(
            "callee-edit: {} twins, at least 4 wanted",
            twins.len()
        ));
    }
    for a in twins {
        let b = std::path::PathBuf::from(a.to_string_lossy().replace(".a.cp", ".b.cp"));
        let (key, (ta, tb)) = (status_key(root, a), (read(a), read(&b)));
        out.extend(callee_edit_gap(&ta, &tb).map(|g| format!("{key}: {g}")));
        for k in [key, status_key(root, &b)] {
            if !passes(&k) {
                out.push(format!("{k}: its check verdict is not the expected one"));
            }
        }
    }
    out
}

/// What keeps `b` from being `a` with only a callee's body edited.
fn callee_edit_gap(a: &str, b: &str) -> Option<&'static str> {
    let split = |t: &str| {
        let (mut on, mut caller, mut callee) = (false, Vec::new(), Vec::new());
        for l in t.lines() {
            match l.trim() {
                "// callee: begin" => on = true,
                "// callee: end" => on = false,
                _ if on => callee.push(l.to_string()),
                _ if l.starts_with("// ") && !l.starts_with("// expect:") => {}
                _ => caller.push(l.to_string()),
            }
        }
        (caller, callee)
    };
    let sig = |c: &[String]| (c.first()).map(|l| l.split(" = ").next().unwrap_or(l).to_string());
    let ((ca, fa), (cb, fb)) = (split(a), split(b));
    if b.is_empty() {
        Some("it has no `.b.cp` twin")
    } else if fa.is_empty() || fa == fb {
        Some("its twin must edit a callee's body")
    } else if sig(&fa) != sig(&fb) {
        Some("its twin changes the callee's signature")
    } else if ca != cb {
        Some("its twin changes more than a callee's body")
    } else {
        None
    }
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

/// p1.7's `std.clean` gate: std checks with no diagnostic under ownership v2.
pub fn std_clean(root: &Path) -> Vec<String> {
    let run = std::process::Command::new("cargo")
        .args(["test", "-q", "-p", "cpl-cases-bin", "--test", "std_clean"])
        .current_dir(root)
        .output();
    match run {
        Ok(o) if o.status.success() => vec![],
        Ok(o) => (String::from_utf8_lossy(&o.stdout).lines())
            .filter(|l| l.starts_with("std."))
            .map(|l| format!("std.clean: {l}"))
            .chain(std::iter::once(
                "std.clean: std checks with diagnostics".to_string(),
            ))
            .collect(),
        Err(e) => vec![format!("std.clean: cargo test did not run: {e}")],
    }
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
    fn a_callee_edit_changes_only_a_body() {
        let a = "// expect: E0602\n// callee: begin\nfn f(a: L) -> lends T = a[0]\n// callee: end\nf(x)\n";
        assert_eq!(callee_edit_gap(a, &a.replace("a[0]", "a[1]")), None);
        assert!(callee_edit_gap(a, &a.replace("lends T", "T")).is_some());
        assert!(callee_edit_gap(a, &a.replace("f(x)", "f(y)")).is_some());
        assert!(callee_edit_gap(a, a).is_some());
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
