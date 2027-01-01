//! Check counter.instances: each case's instances, the most instances of any one generic item
//! and the fns the engine and the C++ run, as rows of `tests/instances.tsv` that may only fall.
//! A change that multiplies instances, one per ownership mode say (plan/next/design/ir.md D6),
//! fails on every case it grows; a `counter: CASE` row of `tests/debt.toml` is the escape.
use crate::Ledger;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const INSTANCES: &str = "tests/instances.tsv";
/// The counts, in a row's order, as `cpl-driver --work` and a worker's `counts` file name them.
pub const NAMES: [&str; 3] = ["insts", "widest", "fns"];

pub type Counts = [u64; 3];
pub type Rows = BTreeMap<String, Counts>;

/// A worker's `counts` file: `NAME<TAB>N` a line, every one of [`NAMES`].
pub fn of_worker(text: &str) -> Option<Counts> {
    let given: BTreeMap<&str, u64> = (text.lines())
        .filter_map(|l| l.split_once('\t'))
        .filter_map(|(k, v)| Some((k, v.parse().ok()?)))
        .collect();
    let mut c = [0; 3];
    for (i, name) in NAMES.iter().enumerate() {
        c[i] = *given.get(name)?;
    }
    Some(c)
}

pub fn read(path: &Path) -> Result<Rows, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn parse(text: &str) -> Result<Rows, String> {
    let header = format!("case\t{}", NAMES.join("\t"));
    let mut lines = text.lines();
    if lines.next() != Some(header.as_str()) {
        return Err(format!("the header is not `{header}`"));
    }
    let mut rows = Rows::new();
    for (i, line) in lines.enumerate() {
        let bad = || {
            format!(
                "line {}: expected CASE and {} counts, got `{line}`",
                i + 2,
                NAMES.len()
            )
        };
        let mut cells = line.split('\t');
        let case = cells
            .next()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(bad)?;
        let mut counts = Counts::default();
        for n in &mut counts {
            *n = cells.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
        }
        if cells.next().is_some() {
            return Err(bad());
        }
        if rows.insert(case.to_owned(), counts).is_some() {
            return Err(format!("line {}: duplicate case `{case}`", i + 2));
        }
    }
    Ok(rows)
}

pub fn render(rows: &Rows) -> String {
    let mut s = format!("case\t{}\n", NAMES.join("\t"));
    for (case, c) in rows {
        let c: Vec<String> = c.iter().map(u64::to_string).collect();
        s += &format!("{case}\t{}\n", c.join("\t"));
    }
    s
}

/// The cases a `counter: CASE` debt row lets grow.
pub fn owed(ledger: &str) -> BTreeSet<String> {
    (crate::status::ledger_items(ledger).iter())
        .filter_map(|v| v.strip_prefix("counter:"))
        .map(|c| c.trim().to_string())
        .collect()
}

pub struct Growth {
    pub case: String,
    pub expected: Counts,
    pub actual: Counts,
}

impl std::fmt::Display for Growth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}: counter grew: {NAMES:?} {:?} -> {:?}",
            self.case, self.expected, self.actual
        )
    }
}

/// `got`'s cases whose counts grew past their row.
pub fn worse(listed: &Rows, got: &Rows) -> Vec<Growth> {
    (got.iter())
        .filter_map(|(case, c)| Some((case, listed.get(case)?, c)))
        .filter(|(_, was, c)| was.iter().zip(*c).any(|(w, n)| n > w))
        .map(|(case, was, c)| Growth {
            case: case.clone(),
            expected: *was,
            actual: *c,
        })
        .collect()
}

/// `listed` with `got` in: new rows and rows no count of which grew always, grown ones when
/// `bless` or owed; rows of cases `kept` refuses dropped.
pub fn merge(
    listed: &Rows,
    got: &Rows,
    bless: bool,
    owed: &BTreeSet<String>,
    kept: impl Fn(&str) -> bool,
) -> Rows {
    let grew: BTreeSet<String> = worse(listed, got)
        .into_iter()
        .map(|growth| growth.case)
        .filter(|c| !bless && !owed.contains(c))
        .collect();
    let mut out = listed.clone();
    out.extend(
        (got.iter())
            .filter(|(c, _)| !grew.contains(c.as_str()))
            .map(|(c, n)| (c.clone(), *n)),
    );
    out.retain(|c, _| kept(c));
    out
}

/// Returns growth outside the debt ledger. Recording runs also update [`INSTANCES`].
pub fn settle(
    root: &Path,
    got: &Rows,
    ledger: Ledger,
    kept: impl Fn(&str) -> bool,
) -> Result<Vec<Growth>, String> {
    let path = root.join(INSTANCES);
    let listed = read(&path)?;
    let owed = owed(&std::fs::read_to_string(root.join("tests/debt.toml")).unwrap_or_default());
    if ledger != Ledger::Check {
        let merged = merge(&listed, got, ledger == Ledger::Bless, &owed, kept);
        if merged != listed {
            crate::artifact::write(&path, render(&merged))
                .map_err(|e| format!("cannot update {}: {e}", path.display()))?;
        }
    }
    Ok(worse(&listed, got)
        .into_iter()
        .filter(|growth| !owed.contains(&growth.case))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(r: &[(&str, Counts)]) -> Rows {
        r.iter().map(|(c, n)| (c.to_string(), *n)).collect()
    }

    #[test]
    fn check_reports_growth_without_recording_improvements() {
        let root = std::env::temp_dir().join(format!("cpl-counts-{}", std::process::id()));
        let path = root.join(INSTANCES);
        let before = render(&rows(&[("a", [3, 1, 3]), ("b", [5, 2, 5])]));
        std::fs::create_dir_all(root.join("tests")).unwrap();
        crate::artifact::write(&path, &before).unwrap();
        let got = rows(&[("a", [4, 1, 3]), ("b", [4, 2, 4])]);
        let growth = settle(&root, &got, Ledger::Check, |_| true).unwrap();
        assert_eq!(growth.len(), 1);
        assert_eq!(growth[0].case, "a");
        assert_eq!(std::fs::read_to_string(path).unwrap(), before);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn damaged_baselines_cannot_hide_growth_or_be_overwritten() {
        let root = std::env::temp_dir().join(format!("cpl-bad-counts-{}", std::process::id()));
        std::fs::create_dir_all(root.join("tests")).unwrap();
        let path = root.join(INSTANCES);
        let before = render(&rows(&[("a", [1, 1, 1])]));
        let got = rows(&[("a", [5, 2, 5])]);
        for ledger in [Ledger::Check, Ledger::Record, Ledger::Bless] {
            assert!(settle(&root, &got, ledger, |_| true).is_err());
            for bad in [
                String::new(),
                format!("{before}\t1\t1\t1\n"),
                format!("{before}other\t1\t1\n"),
                format!("{before}other\t1\t1\t1\t1\n"),
                format!("{before}other\tbad\t1\t1\n"),
                format!("{before}a\t9\t9\t9\n"),
            ] {
                crate::artifact::write(&path, &bad).unwrap();
                assert!(settle(&root, &got, ledger, |_| true).is_err());
                assert_eq!(std::fs::read_to_string(&path).unwrap(), bad);
            }
            std::fs::remove_file(&path).unwrap();
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_grown_count_is_kept_out_and_reported_unless_owed() {
        let listed = rows(&[("a", [3, 1, 3]), ("b", [5, 2, 5]), ("gone", [1, 1, 1])]);
        let got = rows(&[("a", [4, 1, 3]), ("b", [4, 2, 4]), ("new", [9, 9, 9])]);
        assert_eq!(worse(&listed, &got).len(), 1);
        let kept = |c: &str| c != "gone";
        let m = merge(&listed, &got, false, &BTreeSet::new(), kept);
        assert_eq!(
            m,
            rows(&[("a", [3, 1, 3]), ("b", [4, 2, 4]), ("new", [9, 9, 9])])
        );
        let owed = owed("item = \"counter: a\"\n");
        assert_eq!(merge(&listed, &got, false, &owed, kept)["a"], [4, 1, 3]);
        assert_eq!(parse(&render(&m)), Ok(m));
        assert_eq!(of_worker("insts\t2\nwidest\t1\nfns\t2\n"), Some([2, 1, 2]));
    }
}
