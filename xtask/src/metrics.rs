//! `tests/metrics.toml`: ratcheted numbers (O6, plan/next/design/testing.md), one line each,
//! `name = { value = N, direction = "down" }`. A number may only move in its direction; the
//! one escape is a `tests/debt.toml` row with `item = "metric: NAME"`. `xtask arch` checks
//! the numbers it can measure in seconds against the file, and with `--base` checks every
//! commit's file against its parent's, so a worse number can't hide inside a batch.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const METRICS: &str = "tests/metrics.toml";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Up,
    Down,
}

pub type Metrics = BTreeMap<String, (u64, Dir)>;

pub fn parse(text: &str) -> Result<Metrics, String> {
    let mut out = Metrics::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let bad = || {
            format!(
                "{METRICS}:{}: want `name = {{ value = N, direction = \"up|down\" }}`",
                i + 1
            )
        };
        let (name, rest) = line.split_once('=').ok_or_else(bad)?;
        let field = |key: &str| -> Option<&str> {
            let at = rest.find(&format!("{key} ="))? + key.len() + 2;
            let v = rest[at..].trim_start();
            Some(v.split([',', '}']).next()?.trim().trim_matches('"'))
        };
        let value = field("value")
            .and_then(|v| v.parse().ok())
            .ok_or_else(bad)?;
        let dir = match field("direction") {
            Some("up") => Dir::Up,
            Some("down") => Dir::Down,
            _ => return Err(bad()),
        };
        out.insert(name.trim().to_string(), (value, dir));
    }
    Ok(out)
}

pub fn render(m: &Metrics) -> String {
    let mut s = String::from(
        "# Ratcheted numbers (xtask/src/metrics.rs). Each moves only in its direction; a worse\n\
         # one needs a tests/debt.toml row `item = \"metric: NAME\"`. `cargo xtask arch --fix`\n\
         # records the ones it measures.\n",
    );
    for (name, (value, dir)) in m {
        let d = if *dir == Dir::Up { "up" } else { "down" };
        s += &format!("{name} = {{ value = {value}, direction = \"{d}\" }}\n");
    }
    s
}

fn worse(old: u64, new: u64, dir: Dir) -> bool {
    match dir {
        Dir::Up => new < old,
        Dir::Down => new > old,
    }
}

/// The numbers `xtask arch` measures itself (seconds, no build).
pub fn measure(
    root: &Path,
    groups: &BTreeMap<String, BTreeSet<String>>,
) -> (Metrics, Option<String>) {
    let crates = crate::ws::crates(root);
    let lines = |dir: &Path| -> u64 {
        (crate::exit::files(dir, "rs").iter())
            .map(|f| std::fs::read_to_string(f).map_or(0, |t| t.lines().count() as u64))
            .sum()
    };
    let old: u64 = (groups.get("old").into_iter().flatten())
        .filter_map(|n| crates.get(n))
        .map(|c| lines(&c.dir.join("src")) + lines(&c.dir.join("tests")))
        .sum();
    let mut out = Metrics::from([
        ("old-pipeline-lines".to_string(), (old, Dir::Down)),
        (
            "forms-gaps".to_string(),
            (crate::forms::gaps(root), Dir::Down),
        ),
    ]);
    match crate::checkstate::measure(root) {
        Ok(state) => {
            out.extend(state.map(|(name, n)| (name.to_string(), (n, Dir::Down))));
            (out, None)
        }
        Err(error) => (out, Some(error)),
    }
}

/// Names `tests/debt.toml` lets get worse.
pub(crate) fn owed(root: &Path) -> BTreeSet<String> {
    let text = std::fs::read_to_string(root.join(crate::debt::LEDGER)).unwrap_or_default();
    (crate::debt::parse(&text).unwrap_or_default().iter())
        .flat_map(crate::debt::items)
        .filter_map(|i| i.strip_prefix("metric: ").map(str::to_string))
        .collect()
}

/// `recorded` with each of `measured`'s numbers that is new or no worse: a number a debt row
/// lets get worse stays recorded as it was, so `--fix` never writes the debt into the baseline.
pub fn advanced(recorded: &Metrics, measured: &Metrics) -> Metrics {
    let mut next = recorded.clone();
    next.extend(
        (measured.iter())
            .filter(|(name, &(b, dir))| recorded.get(*name).is_none_or(|&(a, _)| !worse(a, b, dir)))
            .map(|(n, v)| (n.clone(), *v)),
    );
    next
}

/// `NAME from A to B` for each number `new` moves against its direction from `old`.
pub fn worsened(old: &Metrics, new: &Metrics, owed: &BTreeSet<String>) -> Vec<String> {
    (new.iter())
        .filter(|(name, _)| !owed.contains(*name))
        .filter_map(|(name, &(b, dir))| {
            let &(a, _) = old.get(name)?;
            worse(a, b, dir).then(|| format!("{name} from {a} to {b}"))
        })
        .collect()
}

pub fn check(
    root: &Path,
    groups: &BTreeMap<String, BTreeSet<String>>,
    base: Option<&str>,
    fix: bool,
) -> Vec<String> {
    let path = root.join(METRICS);
    let recorded = match parse(&std::fs::read_to_string(&path).unwrap_or_default()) {
        Ok(m) => m,
        Err(e) => return vec![e],
    };
    let owed = owed(root);
    let (measured, error) = measure(root, groups);
    let mut out: Vec<String> = worsened(&recorded, &measured, &owed)
        .into_iter()
        .map(|w| format!("{METRICS}: {w}; fix it, or add a debt row `metric: NAME`"))
        .collect();
    out.extend(error);
    let next = advanced(&recorded, &measured);
    if next != recorded {
        if fix && out.is_empty() {
            let _ = crate::artifact::write(&path, render(&next));
            eprintln!("arch: wrote {METRICS}");
        } else if out.is_empty() {
            out.push(format!(
                "{METRICS} is stale; `cargo xtask arch --fix` records it"
            ));
        }
    }
    if let Some(base) = base {
        out.extend(worsened_since(root, base, &recorded, &owed));
    }
    out
}

/// Each worse number: by the working tree over `base`, and by each commit in `base..HEAD`.
fn worsened_since(root: &Path, base: &str, now: &Metrics, owed: &BTreeSet<String>) -> Vec<String> {
    let at = |rev: &str| {
        crate::output(root, "git", &["show", &format!("{rev}:{METRICS}")])
            .and_then(|t| parse(&t).ok())
    };
    let mut out: Vec<String> = (at(base).into_iter())
        .flat_map(|old| worsened(&old, now, owed))
        .map(|w| format!("{METRICS}: {w} over {base}"))
        .collect();
    let range = format!("{base}..HEAD");
    let commits = crate::output(
        root,
        "git",
        &["rev-list", "--reverse", &range, "--", METRICS],
    )
    .unwrap_or_default();
    for c in commits.lines() {
        if let (Some(old), Some(new)) = (at(&format!("{c}^")), at(c)) {
            let short = &c[..c.len().min(9)];
            out.extend(
                worsened(&old, &new, owed)
                    .into_iter()
                    .map(|w| format!("commit {short}: {w}")),
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_may_only_move_in_its_direction_unless_owed() {
        let old = parse(
            "a = { value = 10, direction = \"down\" }\nb = { value = 5, direction = \"up\" }\n",
        )
        .unwrap();
        let new = parse(&render(&Metrics::from([
            ("a".to_string(), (11, Dir::Down)),
            ("b".to_string(), (6, Dir::Up)),
        ])))
        .unwrap();
        assert_eq!(
            worsened(&old, &new, &BTreeSet::new()),
            vec!["a from 10 to 11"]
        );
        assert!(worsened(&old, &new, &BTreeSet::from(["a".to_string()])).is_empty());
        assert!(worsened(&new, &old, &BTreeSet::new()).contains(&"b from 6 to 5".to_string()));
        assert!(parse("a = { value = x }").is_err());
    }
}
