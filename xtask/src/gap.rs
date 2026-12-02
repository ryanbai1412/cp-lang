//! `cargo xtask gap [--fix]`: the facts of `plan/next/gap.md`'s crate tables, measured one way.
//! A crate's lines are every line of its `src/**.rs`, then of its `tests/**.rs` when it has
//! any (`src/tests`); a row naming several crates joins theirs with ` + `. Without `--fix`
//! it lists each Lines cell that differs from the measure; with it, it rewrites them.
use std::collections::BTreeMap;
use std::path::Path;

pub const GAP: &str = "plan/next/gap.md";

/// `crate -> (src lines, tests lines)` for every workspace crate.
fn measure(root: &Path) -> BTreeMap<String, (usize, usize)> {
    let lines = |dir: &Path| -> usize {
        (crate::exit::files(dir, "rs").iter())
            .map(|f| std::fs::read_to_string(f).map_or(0, |t| t.lines().count()))
            .sum()
    };
    (crate::ws::crates(root).into_values())
        .map(|c| {
            (
                c.name,
                (lines(&c.dir.join("src")), lines(&c.dir.join("tests"))),
            )
        })
        .collect()
}

fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// The crates a Today cell names: `cpl-next-link, -opt` is `cpl-next-link` and `cpl-next-opt`.
fn named(cell: &str) -> Vec<String> {
    let parts: Vec<&str> = cell.split(',').map(str::trim).collect();
    let first = parts.first().copied().unwrap_or("");
    let stem = first.rfind('-').map_or("", |i| &first[..i]);
    (parts.iter())
        .map(|p| match p.strip_prefix('-') {
            Some(rest) => format!("{stem}-{rest}"),
            None => p.to_string(),
        })
        .collect()
}

/// The Lines cell for `crates`, or `None` if one is no workspace crate.
fn cell(facts: &BTreeMap<String, (usize, usize)>, crates: &[String]) -> Option<String> {
    let each = (crates.iter())
        .map(|c| {
            let &(src, tests) = facts.get(c)?;
            Some(match tests {
                0 => thousands(src),
                _ => format!("{}/{}", thousands(src), thousands(tests)),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(each.join(" + "))
}

/// `text` with every crate row's Lines cell measured, and the cells that changed.
pub fn regenerate(text: &str, facts: &BTreeMap<String, (usize, usize)>) -> (String, Vec<String>) {
    let mut out = String::new();
    let mut stale = Vec::new();
    let mut in_crates = false;
    for line in text.lines() {
        if line.starts_with("| Today | Lines |") {
            in_crates = true;
        } else if !line.starts_with('|') {
            in_crates = false;
        }
        let cols: Vec<&str> = line.split('|').collect();
        let fresh = (in_crates && cols.len() > 3)
            .then(|| cell(facts, &named(cols[1].trim())))
            .flatten();
        match fresh {
            Some(f) if cols[2].trim() != f => {
                stale.push(format!("{}: {} -> {f}", cols[1].trim(), cols[2].trim()));
                let mut cols = cols.clone();
                let padded = format!(" {f} ");
                cols[2] = &padded;
                out += &cols.join("|");
            }
            _ => out += line,
        }
        out.push('\n');
    }
    (out, stale)
}

/// The Lines cells of gap.md the measure disagrees with.
pub fn stale(root: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(root.join(GAP)).unwrap_or_default();
    regenerate(&text, &measure(root)).1
}

pub fn main(root: &Path, args: &[String]) -> bool {
    let fix = args.iter().any(|a| a == "--fix");
    let path = root.join(GAP);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let (fresh, stale) = regenerate(&text, &measure(root));
    stale.iter().for_each(|s| println!("{s}"));
    if fix && !stale.is_empty() {
        return crate::artifact::write(&path, fresh).is_ok();
    }
    stale.is_empty() || fix
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_gets_its_crates_lines_by_the_one_method() {
        let facts: BTreeMap<String, (usize, usize)> = [
            ("cpl-next-link".to_string(), (3596, 0)),
            ("cpl-next-opt".to_string(), (885, 12)),
        ]
        .into();
        assert_eq!(
            named("cpl-next-link, -opt"),
            ["cpl-next-link", "cpl-next-opt"]
        );
        let md = "| Today | Lines | V |\n|---|---|---|\n| cpl-next-link, -opt | 1 | keep |\n| nope | 2 | x |\n\ntext\n";
        let (out, stale) = regenerate(md, &facts);
        assert_eq!(stale.len(), 1);
        assert!(
            out.contains("| cpl-next-link, -opt | 3,596 + 885/12 | keep |"),
            "{out}"
        );
        assert!(out.contains("| nope | 2 | x |"));
        assert_eq!(thousands(1234567), "1,234,567");
    }
}
