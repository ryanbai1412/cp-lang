//! `check.coercion-table` (plan/next/design/check.md 4.5, K4b): every implicit conversion
//! R04.4.22's closed list names, and `@coerce` (R06.4.12), has a row in cpl-check's
//! `COERCIONS` and a conformance case whose `// rule:` cites it; every row cites a rule the
//! spec states. Not covered: that no two rows match one pair of shapes.
use std::collections::BTreeSet;
use std::path::Path;

const LIST: &str = "spec/core/04-indices.md";
const TABLE: &str = "crates/cpl-check/src/coerce.rs";
const FROM: &str = "The language's implicit conversions are this closed list";
const TO: &str = "A general implicit `Into`";

pub fn check(root: &Path) -> Vec<String> {
    let read = |p: &str| std::fs::read_to_string(root.join(p)).map_err(|e| format!("{p}: {e}"));
    let (list, table) = match (read(LIST), read(TABLE)) {
        (Ok(l), Ok(t)) => (l, t),
        (l, t) => return l.err().into_iter().chain(t.err()).collect(),
    };
    let Some(span) = list
        .find(FROM)
        .and_then(|a| Some(&list[a..a + list[a..].find(TO)?]))
    else {
        return vec![format!(
            "check.coercion-table: {LIST} has no `{FROM}` ... `{TO}` span"
        )];
    };
    let mut wanted: BTreeSet<String> = ids(span, "(R04.4.").into_iter().collect();
    wanted.remove("R04.4.22");
    wanted.insert("R06.4.12".to_string());
    let rows = ids(&table, "\"R");
    let mut spec = String::new();
    for f in crate::exit::files(&root.join("spec/core"), "md") {
        spec.push_str(&std::fs::read_to_string(&f).unwrap_or_default());
    }
    let mut cited = BTreeSet::new();
    for f in crate::exit::files(&root.join("spec/conformance"), "cp") {
        let text = std::fs::read_to_string(&f).unwrap_or_default();
        for line in text.lines().take_while(|l| l.starts_with("//")) {
            if let Some(r) = line.strip_prefix("// rule:") {
                cited.extend(
                    r.split([',', ' '])
                        .filter(|s| !s.is_empty())
                        .map(|s| format!("R{s}")),
                );
            }
        }
    }
    let mut out = Vec::new();
    for r in &wanted {
        if !rows.contains(r) {
            out.push(format!("check.coercion-table: {r} converts implicitly (R04.4.22) but {TABLE}'s COERCIONS has no row for it"));
        }
        if !cited.contains(r) {
            out.push(format!("check.coercion-table: {r} converts implicitly but no spec/conformance case's `// rule:` cites it"));
        }
    }
    for r in rows.iter().collect::<BTreeSet<_>>() {
        if !spec.contains(&format!("({r})")) && !spec.contains(&format!("({r},")) {
            out.push(format!(
                "check.coercion-table: COERCIONS cites {r}, which spec/core states nowhere"
            ));
        }
    }
    out
}

/// The rule ids in `text` that start right after `open`, as `R04.4.23`.
fn ids(text: &str, open: &str) -> Vec<String> {
    let lead = &open[open.find('R').unwrap_or(0)..];
    text.match_indices(open)
        .filter_map(|(at, _)| {
            let rest = &text[at + open.len() - lead.len()..];
            let n = rest
                .char_indices()
                .take_while(|(_, c)| c.is_ascii_digit() || *c == '.' || *c == 'R')
                .last()
                .map(|(i, c)| i + c.len_utf8())?;
            Some(rest[..n].trim_end_matches('.').to_string())
        })
        .collect()
}
