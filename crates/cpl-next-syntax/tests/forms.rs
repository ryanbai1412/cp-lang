//! The `cases` column of `forms.toml` (check forms.sync): each surface form's cases hold it,
//! read by parsing them. `CPL_FORMS_FIX=1` fills each `gap` cell with the smallest clean
//! conformance case that holds the form.
// An integration test reads fixtures; stage purity binds the library, not its tests.
#![allow(clippy::disallowed_macros, clippy::disallowed_methods)]

use cpl_next_syntax::parse;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn cases(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            cases(&p, out);
        } else if p.extension().is_some_and(|x| x == "cp") {
            out.push(p);
        }
    }
}

#[test]
fn each_forms_cases_hold_it() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("spec/conformance");
    let mut paths = Vec::new();
    cases(&dir, &mut paths);
    // Each case's id with the forms it holds, and the best case per form: clean, then short.
    let mut held: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut best: BTreeMap<String, (bool, usize, String)> = BTreeMap::new();
    for p in &paths {
        let Ok(text) = std::fs::read_to_string(p) else {
            continue;
        };
        let id = p.strip_prefix(&dir).unwrap().to_string_lossy().into_owned();
        let file = parse(&text);
        let kinds: BTreeSet<String> = std::iter::once(file.root.clone())
            .chain(file.root.descendants())
            .map(|n| format!("{:?}", n.kind()))
            .collect();
        let key = (!file.diagnostics.is_empty(), text.len(), id.clone());
        for k in &kinds {
            let b = best.entry(k.clone()).or_insert_with(|| key.clone());
            *b = std::cmp::min(b.clone(), key.clone());
        }
        held.insert(id, kinds);
    }
    let path = root.join("forms.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    let fix = std::env::var_os("CPL_FORMS_FIX").is_some();
    let (mut form, mut out, mut wrong) = (String::new(), String::new(), Vec::new());
    for line in text.lines() {
        if let Some(id) = line.strip_prefix("id = \"syntax:") {
            form = id.trim_end_matches('"').to_string();
        } else if line.starts_with("id = ") {
            form.clear();
        }
        let cell = line
            .strip_prefix("cases = \"")
            .map(|c| c.trim_end_matches('"'));
        match cell {
            Some("gap") if fix && best.contains_key(&form) => {
                out += &format!("cases = \"{}\"\n", best[&form].2);
                continue;
            }
            Some(c) if !form.is_empty() && c != "gap" && !c.starts_with("n/a: ") => {
                for id in c.split_whitespace() {
                    if !held.get(id).is_some_and(|k| k.contains(&form)) {
                        wrong.push(format!("{form}: {id} does not hold it"));
                    }
                }
            }
            _ => {}
        }
        out += &format!("{line}\n");
    }
    if fix {
        std::fs::write(&path, out).unwrap();
    }
    assert!(wrong.is_empty(), "forms.toml cases:\n{}", wrong.join("\n"));
}
