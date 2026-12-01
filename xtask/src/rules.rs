//! `arch.toml`: the crate graph of handbook/design/v2/01-crates.md as data.
use std::collections::{BTreeMap, BTreeSet};

pub struct Layer {
    pub rank: u32,
    pub deps: BTreeSet<String>,
    /// Purity patterns this crate may use (`cpl-next-db` holds the only Mutex).
    pub purity_exempt: Vec<String>,
}

pub struct Arch {
    pub layers: BTreeMap<String, Layer>,
    pub groups: BTreeMap<String, BTreeSet<String>>,
    /// Compiler crates a tool may name.
    pub tool_compiler_deps: BTreeSet<String>,
}

impl Arch {
    pub fn parse(text: &str) -> Result<Arch, String> {
        let mut layers = BTreeMap::new();
        let mut groups = BTreeMap::new();
        let mut tool_compiler_deps = BTreeSet::new();
        let mut section = String::new();
        let mut fields: BTreeMap<String, String> = BTreeMap::new();
        let mut finish = |section: &str, fields: &BTreeMap<String, String>| -> Result<(), String> {
            if section.is_empty() {
                return Ok(());
            }
            if let Some(g) = section.strip_prefix("group.") {
                groups.insert(g.to_string(), list(fields.get("members")));
            } else if section == "tools" {
                tool_compiler_deps = list(fields.get("compiler_deps"));
            } else {
                let rank = (fields.get("rank"))
                    .and_then(|r| r.parse().ok())
                    .ok_or(format!("arch.toml: [{section}] has no rank"))?;
                let layer = Layer {
                    rank,
                    deps: list(fields.get("deps")),
                    purity_exempt: list(fields.get("purity_exempt")).into_iter().collect(),
                };
                layers.insert(section.to_string(), layer);
            }
            Ok(())
        };
        let mut pending = String::new();
        for raw in text.lines() {
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if !pending.is_empty() {
                pending.push(' ');
                pending.push_str(line);
                if line.contains(']') {
                    let (k, v) = pending.split_once('=').unwrap_or_default();
                    fields.insert(k.trim().to_string(), v.trim().to_string());
                    pending.clear();
                }
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') && !line.contains('=') {
                finish(&section, &fields)?;
                section = line.trim_matches(|c| c == '[' || c == ']').to_string();
                fields.clear();
            } else if let Some((k, v)) = line.split_once('=') {
                if v.contains('[') && !v.contains(']') {
                    pending = line.to_string();
                } else {
                    fields.insert(k.trim().to_string(), v.trim().to_string());
                }
            }
        }
        finish(&section, &fields)?;
        Ok(Arch {
            layers,
            groups,
            tool_compiler_deps,
        })
    }

    pub fn group(&self, g: &str) -> BTreeSet<String> {
        self.groups.get(g).cloned().unwrap_or_default()
    }
}

fn list(v: Option<&String>) -> BTreeSet<String> {
    let Some(v) = v else {
        return BTreeSet::new();
    };
    (v.trim().trim_matches(|c| c == '[' || c == ']').split(','))
        .map(|s| s.trim().trim_matches('"').to_string())
        .filter(|s| !s.is_empty())
        .collect()
}
