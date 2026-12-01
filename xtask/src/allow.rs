//! `arch-allow.toml`: every known violation, per rule and key, with a count that may only
//! shrink (handbook/design/v2/08-enforcement.md, "The allowlist").
use std::collections::BTreeMap;

/// rule -> key -> count
pub type Counts = BTreeMap<String, BTreeMap<String, usize>>;

pub fn parse(text: &str) -> Counts {
    let mut out = Counts::new();
    let mut rule = String::new();
    for line in text.lines() {
        let line = line.split(" #").next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(r) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            rule = r.to_string();
            out.entry(rule.clone()).or_default();
        } else if let Some((k, v)) = line.rsplit_once('=') {
            let key = k.trim().trim_matches('"').to_string();
            if let Ok(n) = v.trim().parse() {
                out.entry(rule.clone()).or_default().insert(key, n);
            }
        }
    }
    out
}

pub fn render(c: &Counts) -> String {
    let mut s = String::from(
        "# Known violations of the architecture rules (handbook/design/v2/08-enforcement.md).\n\
         # Counts may only go down: `cargo xtask arch --fix` lowers them, CI rejects any rise.\n\
         # The end state is an empty file.\n",
    );
    for (rule, keys) in c {
        if keys.is_empty() {
            continue;
        }
        s.push_str(&format!("\n[{rule}]\n"));
        for (k, n) in keys {
            s.push_str(&format!("\"{k}\" = {n}\n"));
        }
    }
    s
}

pub fn total(c: &Counts, rule: &str) -> usize {
    c.get(rule).map(|k| k.values().sum()).unwrap_or(0)
}
