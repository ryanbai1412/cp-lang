//! The compiler crates' public surface (check arch.contracts, visibility): every top-level
//! `pub` item of a compiler crate (`check::COMPILER`), one line each, in `plan/next/surface.tsv`. A commit that
//! adds or drops one shows it there for review; `cargo xtask arch --fix` rewrites the file and
//! CI's arch (without `--fix`) fails while it is stale.
use crate::ws::{self, Crate};
use std::collections::BTreeMap;
use std::path::Path;

pub const SURFACE: &str = "plan/next/surface.tsv";

const KINDS: &[&str] = &[
    "fn ", "struct ", "enum ", "trait ", "type ", "const ", "static ", "mod ", "use ",
];

/// A top-level `pub` item's kind and name (a `use` keeps its whole path), else None.
pub fn item(line: &str) -> Option<String> {
    let rest = line.strip_prefix("pub ")?;
    let rest = rest.strip_prefix("unsafe ").unwrap_or(rest);
    let kind = KINDS.iter().find(|k| rest.starts_with(**k))?;
    let after = &rest[kind.len()..];
    let name = match *kind {
        "use " => after.trim_end().trim_end_matches(';').to_string(),
        _ => after
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .next()
            .unwrap_or("")
            .to_string(),
    };
    Some(format!("{}{name}", kind))
}

/// The surface as `surface.tsv` holds it: `file<TAB>item`, sorted.
pub fn measure(root: &Path, crates: &BTreeMap<String, Crate>) -> String {
    let mut lines = Vec::new();
    for c in crates.values().filter(|c| crate::check::compiler(&c.name)) {
        for file in ws::sources(&c.dir) {
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            let rel = file
                .strip_prefix(root)
                .unwrap_or(&file)
                .display()
                .to_string();
            let code = crate::arch::non_test_code(&file, &text);
            lines.extend(code.lines().filter_map(item).map(|i| format!("{rel}\t{i}")));
        }
    }
    lines.sort();
    lines.dedup();
    lines.into_iter().map(|l| l + "\n").collect()
}

/// What changed against the recorded file, or nothing; with `fix`, records it.
pub fn check(root: &Path, crates: &BTreeMap<String, Crate>, fix: bool) -> Vec<String> {
    let path = root.join(SURFACE);
    let now = measure(root, crates);
    let was = std::fs::read_to_string(&path).unwrap_or_default();
    if now == was {
        return vec![];
    }
    if fix {
        let _ = crate::artifact::write(&path, &now);
        eprintln!("arch: wrote {SURFACE}");
        return vec![];
    }
    let (old, new): (Vec<&str>, Vec<&str>) = (was.lines().collect(), now.lines().collect());
    let mut out: Vec<String> = (new.iter().filter(|l| !old.contains(l)))
        .map(|l| format!("{SURFACE}: new pub item {l}"))
        .chain(
            old.iter()
                .filter(|l| !new.contains(l))
                .map(|l| format!("{SURFACE}: gone {l}")),
        )
        .take(10)
        .collect();
    out.push(format!(
        "{SURFACE} is stale; `cargo xtask arch --fix` records the surface"
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::item;

    #[test]
    fn item_reads_top_level_pub_items_only() {
        assert_eq!(
            item("pub fn check(cx: &C) -> R {").as_deref(),
            Some("fn check")
        );
        assert_eq!(item("pub struct Key {").as_deref(), Some("struct Key"));
        assert_eq!(item("pub use a::{b, c};").as_deref(), Some("use a::{b, c}"));
        assert_eq!(item("pub(crate) fn x() {}"), None);
        assert_eq!(item("    pub fn method(&self) {}"), None);
        assert_eq!(item("fn private() {}"), None);
    }
}
