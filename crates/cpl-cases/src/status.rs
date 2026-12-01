//! `tests/status.tsv` at the repository root: every case's verdict as of the last run that
//! wrote it, one `case<TAB>status<TAB>note` row per case, sorted. What a case should do is in
//! its own header; this file says only what the implementation does today.
//!
//! Verdicts are ordered `pass` > `error-typed` > `unbuilt` > the `wrong-*` kinds and other
//! findings > `crash` and `timeout`. A run writes a better verdict back, and fails on a worse or
//! different one unless `CPL_BLESS=1` records it, so a regression is always a visible edit to
//! this file.

use std::collections::BTreeMap;
use std::path::Path;

pub const HEADER: &str = "case\tstatus\tnote";

/// A case's recorded verdict and the first line of what it gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub status: String,
    pub note: String,
}

impl Row {
    /// The row for a run's verdict: `detail` cut to one line short enough to read in a diff.
    pub fn new(status: &str, detail: &str) -> Row {
        let line = detail.lines().next().unwrap_or("").replace('\t', " ");
        let note: String = line.chars().take(160).collect();
        Row {
            status: status.to_string(),
            note,
        }
    }
}

/// Lower is better; verdicts of one rank differ in kind, not in how bad they are.
pub fn rank(status: &str) -> u8 {
    match status {
        "pass" => 0,
        "error-typed" => 1,
        "unbuilt" => 2,
        "crash" | "timeout" => 4,
        _ => 3,
    }
}

pub fn parse(text: &str) -> Result<BTreeMap<String, Row>, String> {
    let mut rows = BTreeMap::new();
    for (n, line) in text.lines().enumerate() {
        if n == 0 && line == HEADER || line.is_empty() {
            continue;
        }
        let mut cols = line.splitn(3, '\t');
        let (Some(id), Some(status)) = (cols.next(), cols.next()) else {
            return Err(format!("line {}: wanted `case<TAB>status<TAB>note`", n + 1));
        };
        let row = Row {
            status: status.to_string(),
            note: cols.next().unwrap_or("").to_string(),
        };
        if rows.insert(id.to_string(), row).is_some() {
            return Err(format!("line {}: {id} is listed twice", n + 1));
        }
    }
    Ok(rows)
}

pub fn render(rows: &BTreeMap<String, Row>) -> String {
    let mut out = format!("{HEADER}\n");
    for (id, r) in rows {
        out += &format!("{id}\t{}\t{}\n", r.status, r.note);
    }
    out
}

pub fn read(path: &Path) -> BTreeMap<String, Row> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    parse(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// How one case's run compares with its row.
#[derive(Debug, PartialEq, Eq)]
pub enum Change {
    Same,
    /// Better, or a passing case with no row yet: written back.
    Better,
    /// Worse, a different verdict of the same rank, or a new case that doesn't pass.
    Worse,
}

pub fn compare(listed: Option<&Row>, got: &Row) -> Change {
    match listed {
        Some(l) if l.status == got.status => Change::Same,
        Some(l) if rank(&got.status) < rank(&l.status) => Change::Better,
        None if got.status == "pass" => Change::Better,
        _ => Change::Worse,
    }
}

/// `listed` with the runs in `got` written over it: better rows always, worse ones only when
/// `bless`, and the rows of `gone` cases (no longer on disk) dropped. A same-verdict row takes
/// the new note.
pub fn merge(
    listed: &BTreeMap<String, Row>,
    got: &BTreeMap<String, Row>,
    gone: &[String],
    bless: bool,
) -> BTreeMap<String, Row> {
    let mut out = listed.clone();
    for (id, row) in got {
        if bless || compare(listed.get(id), row) != Change::Worse {
            out.insert(id.clone(), row.clone());
        }
    }
    for id in gone {
        out.remove(id);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(s: &str) -> Row {
        Row::new(s, "")
    }

    #[test]
    fn a_verdict_is_better_only_by_rank() {
        assert_eq!(
            compare(Some(&row("wrong-reject")), &row("pass")),
            Change::Better
        );
        assert_eq!(
            compare(Some(&row("timeout")), &row("unbuilt")),
            Change::Better
        );
        assert_eq!(compare(Some(&row("pass")), &row("unbuilt")), Change::Worse);
        assert_eq!(
            compare(Some(&row("wrong-reject")), &row("wrong-output")),
            Change::Worse
        );
        assert_eq!(
            compare(Some(&row("unbuilt")), &Row::new("unbuilt", "other")),
            Change::Same
        );
        assert_eq!(compare(None, &row("pass")), Change::Better);
        assert_eq!(compare(None, &row("unbuilt")), Change::Worse);
    }

    #[test]
    fn a_merge_writes_back_only_what_got_better_unless_blessed() {
        let listed =
            parse("case\tstatus\tnote\na\tpass\t\nb\twrong-reject\tE0201\nc\tunbuilt\tx\n")
                .unwrap();
        let got: BTreeMap<_, _> = [("a", "unbuilt"), ("b", "pass"), ("d", "pass")]
            .into_iter()
            .map(|(id, s)| (id.to_string(), row(s)))
            .collect();
        let merged = merge(&listed, &got, &["c".to_string()], false);
        assert_eq!(
            render(&merged),
            "case\tstatus\tnote\na\tpass\t\nb\tpass\t\nd\tpass\t\n"
        );
        let blessed = merge(&listed, &got, &[], true);
        assert_eq!(blessed["a"].status, "unbuilt");
        assert_eq!(parse(&render(&blessed)).unwrap(), blessed);
    }

    #[test]
    fn a_row_listed_twice_or_cut_short_is_refused() {
        assert!(parse("a\tpass\t\na\tpass\t\n")
            .unwrap_err()
            .contains("twice"));
        assert!(parse("a\n").is_err());
        assert_eq!(Row::new("wrong-error", "x\ty\nmore").note, "x y");
    }
}
