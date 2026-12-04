//! `cargo xtask gap [--fix]`: the facts of `plan/next/gap.md`'s crate tables, measured one way.
//! A crate's lines are every line of its `src/**.rs`, then of its `tests/**.rs` when it has
//! any (`src/tests`); a row naming several crates joins theirs with ` + `. Without `--fix`
//! it lists each Lines cell that differs from the measure; with it, it rewrites them.
//! The rows cover the workspace: every crate is in a row, and a row names only workspace
//! crates unless its Lines cell is `gone` (a deleted or merged crate, its Work citing the
//! commit), which names none. Those `--fix` can't write: they need the commit that did it.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const GAP: &str = "plan/next/gap.md";
/// The Lines cell of a row for crates the workspace no longer has.
const GONE: &str = "gone";
/// The start of gap.md's line counting built checks, which [`refresh`] keeps true.
const CHECKS_FACT: &str = "- Checks: ";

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

/// The crates a Today cell names: `cpl-link, -opt` is `cpl-link` and `cpl-opt`.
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

/// `text` with every crate row's Lines cell measured, and the cells that changed or that
/// misname the workspace: a crate in no row, a row naming no crate it should.
pub fn regenerate(text: &str, facts: &BTreeMap<String, (usize, usize)>) -> (String, Vec<String>) {
    let mut out = String::new();
    let mut stale = Vec::new();
    let mut listed = BTreeSet::new();
    let mut in_crates = false;
    for line in text.lines() {
        if line.starts_with("| Today | Lines |") {
            in_crates = true;
        } else if !line.starts_with('|') {
            in_crates = false;
        }
        let cols: Vec<&str> = line.split('|').collect();
        let row = in_crates && cols.len() > 3 && !line.starts_with("| Today ");
        let row = row && !cols[1].trim().starts_with("---");
        if row {
            let (today, lines) = (cols[1].trim(), cols[2].trim());
            let crates = named(today);
            stale.extend(misnamed(today, lines, &crates, facts));
            listed.extend(crates);
        }
        let fresh = (row && cols[2].trim() != GONE).then(|| cell(facts, &named(cols[1].trim())));
        let fresh = fresh.flatten();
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
    let unlisted = facts.keys().filter(|c| !listed.contains(*c));
    stale.extend(unlisted.map(|c| format!("{c}: a workspace crate in no row")));
    (out, stale)
}

/// What a row says wrongly of the workspace: a live row naming a crate it lacks, or a
/// `gone` row naming one it has.
fn misnamed(
    today: &str,
    lines: &str,
    crates: &[String],
    facts: &BTreeMap<String, (usize, usize)>,
) -> Option<String> {
    let (live, dead): (Vec<&String>, Vec<&String>) =
        crates.iter().partition(|c| facts.contains_key(*c));
    let join = |v: &[&String]| {
        (v.iter().map(|c| c.as_str()))
            .collect::<Vec<_>>()
            .join(", ")
    };
    match lines == GONE {
        true if !live.is_empty() => Some(format!(
            "{today}: marked `{GONE}`, but {} is a workspace crate",
            join(&live)
        )),
        false if !dead.is_empty() => Some(format!(
            "{today}: {} is no workspace crate; split the row, or mark it `{GONE}` citing the commit",
            join(&dead)
        )),
        _ => None,
    }
}

/// gap.md's count of checks, as checks.toml and requirements.toml have it today.
fn checks_fact(root: &Path) -> String {
    let read = |f: &str| std::fs::read_to_string(root.join(f)).unwrap_or_default();
    let (checks, reqs) = (
        read(crate::links::CHECKS),
        read("plan/next/requirements.toml"),
    );
    let count = |text: &str, line: &str| text.lines().filter(|l| l.trim() == line).count();
    format!(
        "{CHECKS_FACT}{} of the {} in `checks.toml` are built; {} requirements cite them (`req.linked`).",
        count(&checks, "built = true"),
        count(&checks, "[[check]]"),
        count(&reqs, "[[req]]"),
    )
}

/// `text` with its [`CHECKS_FACT`] line set to `fact`, and the stale line if it differed.
fn refact(text: &str, fact: &str) -> (String, Option<String>) {
    let mut stale = None;
    let mut out = String::new();
    for line in text.lines() {
        match line.starts_with(CHECKS_FACT) && line != fact {
            true => {
                stale = Some(format!("{line} -> {fact}"));
                out += fact;
            }
            false => out += line,
        }
        out.push('\n');
    }
    (out, stale)
}

/// gap.md refreshed: its Lines cells and its count of checks, with what was stale.
fn refresh(root: &Path, text: &str) -> (String, Vec<String>) {
    let (text, mut stale) = regenerate(text, &measure(root));
    let (text, fact) = refact(&text, &checks_fact(root));
    stale.extend(fact);
    (text, stale)
}

/// What gap.md says that the tree disagrees with.
pub fn stale(root: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(root.join(GAP)).unwrap_or_default();
    refresh(root, &text).1
}

pub fn main(root: &Path, args: &[String]) -> bool {
    let fix = args.iter().any(|a| a == "--fix");
    let path = root.join(GAP);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let (fresh, stale) = refresh(root, &text);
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
            ("cpl-link".to_string(), (3596, 0)),
            ("cpl-opt".to_string(), (885, 12)),
        ]
        .into();
        assert_eq!(named("cpl-link, -opt"), ["cpl-link", "cpl-opt"]);
        let md = "| Today | Lines | V |\n|---|---|---|\n| cpl-link, -opt | 1 | keep |\n| nope | 2 | x |\n\ntext\n";
        let (out, stale) = regenerate(md, &facts);
        assert_eq!(stale.len(), 2, "{stale:?}");
        assert!(stale[1].contains("nope is no workspace crate"), "{stale:?}");
        assert!(
            out.contains("| cpl-link, -opt | 3,596 + 885/12 | keep |"),
            "{out}"
        );
        assert!(out.contains("| nope | 2 | x |"));
        assert_eq!(thousands(1234567), "1,234,567");
    }

    #[test]
    fn the_rows_cover_the_workspace_and_name_only_it() {
        let facts: BTreeMap<String, (usize, usize)> = [
            ("cpl-a".to_string(), (10, 0)),
            ("cpl-b".to_string(), (20, 0)),
            ("cpl-new".to_string(), (5, 0)),
        ]
        .into();
        let md = "| Today | Lines | V |\n|---|---|---|\n| cpl-a, -old | 10 + 1 | x |\n\
                  | cpl-b | gone | merged (abc) |\n| cpl-dead | gone | deleted (def) |\n";
        let (_, stale) = regenerate(md, &facts);
        assert_eq!(
            stale,
            [
                "cpl-a, -old: cpl-old is no workspace crate; split the row, or mark it `gone` citing the commit",
                "cpl-b: marked `gone`, but cpl-b is a workspace crate",
                "cpl-new: a workspace crate in no row",
            ]
        );
    }

    #[test]
    fn the_count_of_checks_is_kept_true() {
        let fact = "- Checks: 2 of the 3 in `checks.toml` are built.";
        let (out, stale) = refact(
            "x\n- Checks: 1 of the 3 in `checks.toml` are built.\ny\n",
            fact,
        );
        assert_eq!(out, format!("x\n{fact}\ny\n"));
        assert!(stale.unwrap().ends_with(&format!("-> {fact}")));
        assert_eq!(refact(&out, fact), (out.clone(), None));
    }
}
