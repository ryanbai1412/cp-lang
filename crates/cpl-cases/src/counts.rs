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

pub fn parse(text: &str) -> Result<Rows, String> {
    let header = format!("case\t{}", NAMES.join("\t"));
    let mut lines = text.lines();
    if lines.next().is_some_and(|h| h != header) {
        return Err(format!("the header is not `{header}`"));
    }
    (lines.enumerate())
        .map(|(i, l)| {
            let bad = || {
                format!(
                    "line {}: `{l}` is not CASE and {} counts",
                    i + 2,
                    NAMES.len()
                )
            };
            let mut cells = l.split('\t');
            let case = cells.next().ok_or_else(bad)?.to_string();
            let n: Vec<u64> = cells
                .map(|c| c.parse().map_err(|_| bad()))
                .collect::<Result<_, _>>()?;
            Ok((case, n.try_into().map_err(|_| bad())?))
        })
        .collect()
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
pub fn settle(root: &Path, got: &Rows, ledger: Ledger, kept: impl Fn(&str) -> bool) -> Vec<Growth> {
    let path = root.join(INSTANCES);
    let listed = parse(&std::fs::read_to_string(&path).unwrap_or_default()).unwrap_or_default();
    let owed = owed(&std::fs::read_to_string(root.join("tests/debt.toml")).unwrap_or_default());
    if ledger != Ledger::Check {
        let merged = merge(&listed, got, ledger == Ledger::Bless, &owed, kept);
        if merged != listed {
            let _ = crate::artifact::write(&path, render(&merged));
        }
    }
    let grown = worse(&listed, got);
    grown
        .into_iter()
        .filter(|growth| !owed.contains(&growth.case))
        .collect()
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
        let growth = settle(&root, &got, Ledger::Check, |_| true);
        assert_eq!(growth.len(), 1);
        assert_eq!(growth[0].case, "a");
        assert_eq!(std::fs::read_to_string(path).unwrap(), before);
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
