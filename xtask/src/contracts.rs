//! The crate edges `plan/next/architecture.md`'s contracts table allows (check arch.contracts):
//! each row names a contract, the crates it owns today (`cpl-next-<name>` or `cpl-<name>`,
//! plus any in brackets), and the contracts it may use, each with everything that one may use
//! (`items and below` reads the same as `items`). A normal dependency of a crate on a
//! crate of another contract the row doesn't list, or of no contract, is a `contract-edges`
//! finding, ratcheted like every other rule until the edges match the table.
use crate::ws::Crate;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const ARCHITECTURE: &str = "plan/next/architecture.md";

pub struct Table {
    /// Contract -> the contracts it may use, expanded.
    pub may_use: BTreeMap<String, BTreeSet<String>>,
    /// Crate -> its contract.
    pub owner: BTreeMap<String, String>,
}

fn cells(line: &str) -> Vec<String> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(|c| c.trim().to_string())
        .collect()
}

/// Reads the table, mapping contracts onto `crates` (the workspace's names).
pub fn parse(doc: &str, crates: &BTreeSet<String>) -> Table {
    let rows: Vec<Vec<String>> = (doc.lines())
        .skip_while(|l| !l.starts_with("| Contract | Owns |"))
        .skip(2)
        .take_while(|l| l.starts_with('|'))
        .map(cells)
        .filter(|c| c.len() >= 4)
        .collect();
    let name = |c: &str| c.trim_matches('`').to_string();
    let order: Vec<String> = rows.iter().map(|r| name(&r[0])).collect();
    let span = |from: &str, to: &str| -> BTreeSet<String> {
        let at = |n: &str| order.iter().position(|o| o == n);
        match (at(from), at(to)) {
            (Some(a), Some(b)) => order[a..=b].iter().cloned().collect(),
            _ => BTreeSet::new(),
        }
    };
    let (compiler, tools) = (span("base", "cpp"), span("cli", "wasm"));
    let mut direct: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut owner = BTreeMap::new();
    for r in &rows {
        let c = name(&r[0]);
        for default in [format!("cpl-next-{c}"), format!("cpl-{c}")] {
            if crates.contains(&default) {
                owner.insert(default, c.clone());
            }
        }
        if let Some((_, rest)) = r[1].split_once('[') {
            let inside = rest.split(']').next().unwrap_or("");
            for k in inside
                .split(',')
                .map(str::trim)
                .filter(|k| crates.contains(*k))
            {
                owner.insert(k.to_string(), c.clone());
            }
        }
        direct.insert(c, r[3].split(',').map(|u| u.trim().to_string()).collect());
    }
    let mut may_use = BTreeMap::new();
    for c in &order {
        let mut set = BTreeSet::from([c.clone()]);
        let mut todo: Vec<String> = direct.get(c).cloned().unwrap_or_default();
        while let Some(u) = todo.pop() {
            let u = u.strip_suffix(" and below").unwrap_or(&u);
            let group = match u {
                "" | "-" | "none" => continue,
                "compiler contracts" => compiler.iter().cloned().collect(),
                "tools" => tools.iter().cloned().collect(),
                _ => vec![u.to_string()],
            };
            for g in group {
                if set.insert(g.clone()) {
                    todo.extend(direct.get(&g).cloned().unwrap_or_default());
                }
            }
        }
        may_use.insert(c.clone(), set);
    }
    Table { may_use, owner }
}

/// `crate -> dep` for each normal dependency the table does not allow.
pub fn violations(root: &Path, crates: &BTreeMap<String, Crate>) -> Vec<String> {
    let doc = std::fs::read_to_string(root.join(ARCHITECTURE)).unwrap_or_default();
    let names: BTreeSet<String> = crates.keys().cloned().collect();
    let t = parse(&doc, &names);
    let mut out = Vec::new();
    for (name, c) in crates {
        let Some(own) = t.owner.get(name) else {
            continue;
        };
        let allowed = &t.may_use[own];
        for d in &c.deps {
            if !t.owner.get(d).is_some_and(|dc| allowed.contains(dc)) {
                out.push(format!("{name} -> {d}"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn may_use_expands_below_and_groups() {
        let doc = "| Contract | Owns | Reads | May use |\n|---|---|---|---|\n\
            | `base` | ids | - | - |\n| `ty` | types | - | base |\n\
            | `items` | names [cpl-next-decls] | - | ty |\n| `check` | t | - | items and below |\n\
            | `cpp` | c | - | ty |\n| `cli` | bin | - | check, tools |\n| `wasm` | w | - | cli |\n";
        let crates: BTreeSet<String> = [
            "cpl-next-base",
            "cpl-next-ty",
            "cpl-next-decls",
            "cpl-next-check",
            "cpl-cli",
        ]
        .map(String::from)
        .into();
        let t = parse(doc, &crates);
        assert_eq!(t.owner["cpl-next-decls"], "items");
        let check: Vec<&str> = t.may_use["check"].iter().map(String::as_str).collect();
        assert_eq!(check, ["base", "check", "items", "ty"]);
        assert!(t.may_use["cli"].contains("wasm") && t.may_use["cli"].contains("ty"));
        assert!(!t.may_use["cpp"].contains("items"));
    }
}
