//! `cargo xtask req`: what "done" means, read from `plan/next/requirements.toml` and the
//! `### area/Un:` use cases in `handbook/product/`, checked for shape and summarised.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const REQUIREMENTS: &str = "plan/next/requirements.toml";
const PRODUCT: &str = "handbook/product";
const ARCHITECTURE: &str = "plan/next/architecture.md";
const FIELDS: [&str; 6] = ["id", "source", "need", "proof", "check", "component"];
const PROOFS: [&str; 5] = ["test", "case", "bench", "arch", "gap"];

/// One `[[req]]` of requirements.toml.
#[derive(Debug, Default)]
pub struct Req {
    pub fields: BTreeMap<String, String>,
    pub line: usize,
}

impl Req {
    fn get(&self, k: &str) -> &str {
        self.fields.get(k).map_or("", String::as_str)
    }
}

/// One `### area/Un: title` block of a use-case doc.
#[derive(Debug)]
pub struct UseCase {
    pub id: String,
    pub doc: String,
    pub status: String,
    pub evidence: String,
}

/// Parses requirements.toml: `[[req]]` tables of `key = "string"` lines.
pub fn parse_reqs(text: &str) -> Result<Vec<Req>, String> {
    let mut reqs: Vec<Req> = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "[[req]]" {
            reqs.push(Req {
                line: n + 1,
                ..Req::default()
            });
            continue;
        }
        let err = |m: &str| format!("{REQUIREMENTS}:{}: {m}", n + 1);
        let (k, v) = line
            .split_once('=')
            .ok_or_else(|| err("expected `key = \"value\"`"))?;
        let v = v.trim();
        let v = (v.len() >= 2 && v.starts_with('"') && v.ends_with('"'))
            .then(|| &v[1..v.len() - 1])
            .ok_or_else(|| err("values are one-line strings"))?;
        let req = reqs
            .last_mut()
            .ok_or_else(|| err("a field before any [[req]]"))?;
        let k = k.trim().to_string();
        if !FIELDS.contains(&k.as_str()) {
            return Err(err(&format!("unknown field `{k}`")));
        }
        if req.fields.insert(k.clone(), v.to_string()).is_some() {
            return Err(err(&format!("`{k}` given twice")));
        }
    }
    Ok(reqs)
}

/// The shape errors of `reqs`: a missing field, an unknown proof, a repeated id.
pub fn shape_errors(reqs: &[Req]) -> Vec<String> {
    let mut errors = Vec::new();
    let mut seen = BTreeSet::new();
    for r in reqs {
        let at = format!("{REQUIREMENTS}:{}", r.line);
        for f in FIELDS {
            if !r.fields.contains_key(f) {
                errors.push(format!("{at}: no `{f}`"));
            }
        }
        for f in ["id", "source", "need"] {
            if r.fields.contains_key(f) && r.get(f).is_empty() {
                errors.push(format!("{at}: empty `{f}`"));
            }
        }
        if !PROOFS.contains(&r.get("proof")) {
            errors.push(format!("{at}: proof must be one of {PROOFS:?}"));
        }
        if !seen.insert(r.get("id").to_string()) {
            errors.push(format!("{at}: id `{}` repeated", r.get("id")));
        }
    }
    errors
}

/// The contract names of architecture.md: the first cell of each `| \`name\` | ...` row.
pub fn contracts(text: &str) -> BTreeSet<String> {
    (text.lines())
        .filter_map(|l| l.strip_prefix("| `")?.split_once("` |"))
        .map(|(name, _)| name.to_string())
        .collect()
}

/// Requirements whose `component` is empty or names no contract.
pub fn component_errors(reqs: &[Req], contracts: &BTreeSet<String>) -> Vec<String> {
    (reqs.iter())
        .filter(|r| !contracts.contains(r.get("component")))
        .map(|r| {
            let at = format!("{REQUIREMENTS}:{}", r.line);
            match r.get("component") {
                "" => format!("{at}: `{}` has no component", r.get("id")),
                o => format!("{at}: component `{o}` is no contract in {ARCHITECTURE}"),
            }
        })
        .collect()
}

/// The use cases of one doc's text.
pub fn parse_use_cases(doc: &str, text: &str) -> Vec<UseCase> {
    let mut out: Vec<UseCase> = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("### ") {
            let id = rest.split(':').next().unwrap_or("");
            let is_use_case = id.split_once("/U").is_some_and(|(area, n)| {
                !area.is_empty() && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())
            });
            if is_use_case {
                out.push(UseCase {
                    id: id.to_string(),
                    doc: doc.to_string(),
                    status: String::new(),
                    evidence: String::new(),
                });
            }
            continue;
        }
        let Some(u) = out.last_mut() else { continue };
        if let Some((_, s)) = line.split_once("Status:") {
            let word = s
                .trim()
                .split(|c: char| !c.is_ascii_alphabetic() && c != '-');
            u.status = word.into_iter().next().unwrap_or("").to_string();
        }
        if let Some(e) = line.strip_prefix("Evidence:") {
            u.evidence = e.trim().to_string();
        }
    }
    out
}

/// The crates a use case's evidence names (`crates/<name>/...`).
fn evidence_crates(evidence: &str) -> BTreeSet<String> {
    evidence
        .split("crates/")
        .skip(1)
        .filter_map(|s| s.split('/').next())
        .map(str::to_string)
        .collect()
}

fn product_docs(root: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "md") {
                out.push(p);
            }
        }
    }
    let mut out = Vec::new();
    walk(&root.join(PRODUCT), &mut out);
    out.sort();
    out
}

pub fn main(root: &Path, args: &[String]) -> bool {
    let list = args.iter().any(|a| a == "--list");
    let text = match std::fs::read_to_string(root.join(REQUIREMENTS)) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{REQUIREMENTS}: {e}");
            return false;
        }
    };
    let reqs = match parse_reqs(&text) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{e}");
            return false;
        }
    };
    let mut errors = shape_errors(&reqs);
    let arch = std::fs::read_to_string(root.join(ARCHITECTURE)).unwrap_or_default();
    errors.extend(component_errors(&reqs, &contracts(&arch)));
    let mut cases = Vec::new();
    for doc in product_docs(root) {
        let rel = doc
            .strip_prefix(root)
            .unwrap_or(&doc)
            .to_string_lossy()
            .into_owned();
        let doc_cases = parse_use_cases(&rel, &std::fs::read_to_string(&doc).unwrap_or_default());
        let cited = reqs.iter().any(|r| r.get("source").contains(rel.as_str()));
        if doc_cases.is_empty() && !cited {
            errors.push(format!(
                "{rel}: no requirement cites it and it has no use cases"
            ));
        }
        cases.extend(doc_cases);
    }
    let mut ids = BTreeSet::new();
    for c in &cases {
        if !ids.insert(c.id.clone()) {
            errors.push(format!("{}: use case `{}` repeated", c.doc, c.id));
        }
    }

    if list {
        for r in &reqs {
            let built = if r.get("check").is_empty() {
                "unbuilt"
            } else {
                "built"
            };
            println!(
                "{:<30} {:<6} {:<8} {}",
                r.get("id"),
                r.get("proof"),
                built,
                r.get("component")
            );
        }
        for c in &cases {
            let crates: Vec<_> = evidence_crates(&c.evidence).into_iter().collect();
            println!("{:<30} {:<10} {}", c.id, c.status, crates.join(","));
        }
    }
    let count = |it: &mut dyn Iterator<Item = String>| {
        let mut m = BTreeMap::<String, usize>::new();
        for k in it {
            *m.entry(k).or_default() += 1;
        }
        m.into_iter()
            .map(|(k, n)| format!("{k} {n}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let built = reqs.iter().filter(|r| !r.get("check").is_empty()).count();
    let owned = reqs
        .iter()
        .filter(|r| !r.get("component").is_empty())
        .count();
    println!(
        "requirements: {} ({}); check built {built}, component set {owned}",
        reqs.len(),
        count(&mut reqs.iter().map(|r| r.get("proof").to_string()))
    );
    println!(
        "use cases: {} ({})",
        cases.len(),
        count(&mut cases.iter().map(|c| c.status.clone()))
    );
    println!(
        "use-case evidence by crate: {}",
        count(&mut cases.iter().flat_map(|c| evidence_crates(&c.evidence)))
    );
    for e in &errors {
        eprintln!("error: {e}");
    }
    errors.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_requirement_needs_every_field_and_a_known_proof() {
        let reqs = parse_reqs("[[req]]\nid = \"a\"\nproof = \"vibes\"\n").unwrap();
        let errors = shape_errors(&reqs);
        assert!(errors.iter().any(|e| e.contains("no `need`")), "{errors:?}");
        assert!(
            errors.iter().any(|e| e.contains("proof must be")),
            "{errors:?}"
        );
    }

    #[test]
    fn unknown_fields_and_bare_values_are_rejected() {
        assert!(parse_reqs("[[req]]\nwho = \"x\"\n").is_err());
        assert!(parse_reqs("[[req]]\nid = x\n").is_err());
        assert!(parse_reqs("id = \"x\"\n").is_err());
    }

    #[test]
    fn a_component_must_name_a_contract_row() {
        let names = contracts("| Contract | Owns |\n|---|---|\n| `check` | types |\n");
        assert_eq!(names.iter().collect::<Vec<_>>(), ["check"]);
        let reqs = parse_reqs(
            "[[req]]\nid = \"a\"\ncomponent = \"check\"\n[[req]]\nid = \"b\"\ncomponent = \"chek\"\n",
        )
        .unwrap();
        let errors = component_errors(&reqs, &names);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("`chek`"), "{errors:?}");
    }

    #[test]
    fn use_cases_carry_status_and_evidence() {
        let text = "### fix/U1: apply\nMilestone: M1. Status: supported\nEvidence: `crates/cpl-cli/tests/a.rs`; `crates/cpl-lsp/x.rs`\n### Not/a use case\n";
        let cases = parse_use_cases("d.md", text);
        assert_eq!(cases.len(), 1);
        assert_eq!(cases[0].status, "supported");
        let crates: Vec<_> = evidence_crates(&cases[0].evidence).into_iter().collect();
        assert_eq!(crates, ["cpl-cli", "cpl-lsp"]);
    }
}
