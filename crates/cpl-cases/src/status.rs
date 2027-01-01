//! `tests/status.tsv` at the repository root: every case's verdict as of the last run that
//! wrote it, in long format: one `case<TAB>stage<TAB>config<TAB>verdict<TAB>note` row per
//! (case, stage, config), sorted. A new backend or profile adds rows, never columns. What a case
//! should do is in its own header; this file says only what the implementation does today.
//!
//! Verdicts are ordered `pass` > `error-typed` > `unbuilt` and `not-run` > the `wrong-*` kinds
//! and other findings > `crash` and `timeout`. A timeout leaves correctness unknown, so a
//! newly observed wrong result still fails. A run writes a better verdict back, and fails on
//! a worse or different one unless it is blessed (`cargo xtask cases --bless`, or
//! `CPL_BLESS=1` under the test suites), so a regression is always a visible edit to this
//! file.
//!
//! A ledger whose runs count their errors (`tests/corpus.tsv`) adds a sixth column, `diags`: how
//! many errors the file gave and their distinct codes, sorted (`4 E0302 E0501`). Of two rows
//! with one verdict, the one with more errors or a code the other lacks is worse, so a cascade
//! behind an unchanged first error still shows.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const HEADER: &str = "case\tstage\tconfig\tverdict\tnote";
/// [`HEADER`] for a ledger whose rows count their errors.
pub const HEADER_DIAGS: &str = "case\tstage\tconfig\tverdict\tnote\tdiags";

/// What one row is about: a case, the stage asked of it (`check`, `run`) and the implementation
/// that answered (`next`, `interp`, `engine`, `cpp`, ...).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key {
    pub case: String,
    pub stage: String,
    pub config: String,
}

impl Key {
    pub fn new(case: &str, stage: &str, config: &str) -> Key {
        Key {
            case: case.to_string(),
            stage: stage.to_string(),
            config: config.to_string(),
        }
    }
}

impl std::fmt::Display for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} [{} {}]", self.case, self.stage, self.config)
    }
}

/// A row's verdict, the first line of what it gave and, where the run counts them, its errors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub verdict: String,
    pub note: String,
    pub diags: Option<Diags>,
}

/// How many errors a run gave and their distinct codes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Diags {
    pub count: usize,
    pub codes: BTreeSet<String>,
}

impl Diags {
    /// Whether `self` has more errors than `was`, or a code `was` lacks.
    pub fn grew_from(&self, was: &Diags) -> bool {
        self.count > was.count || !self.codes.is_subset(&was.codes)
    }

    fn parse(cell: &str) -> Option<Diags> {
        let mut words = cell.split(' ');
        let count = words.next()?.parse().ok()?;
        let codes: BTreeSet<String> = words.map(str::to_string).collect();
        (!codes.contains("")).then_some(Diags { count, codes })
    }
}

impl std::fmt::Display for Diags {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.count)?;
        self.codes.iter().try_for_each(|c| write!(f, " {c}"))
    }
}

impl Row {
    /// The row for a run's verdict: `detail` cut to one line short enough to read in a diff.
    pub fn new(verdict: &str, detail: &str) -> Row {
        let line = detail.lines().next().unwrap_or("").replace('\t', " ");
        let mut note: String = line.chars().take(160).collect();
        note.truncate(note.trim_end().len());
        Row {
            verdict: verdict.to_string(),
            note,
            diags: None,
        }
    }

    /// The verdict with its errors' count and codes, if counted: `reject [6 E0302 E0501]`.
    pub fn outcome(&self) -> String {
        match &self.diags {
            Some(d) => format!("{} [{d}]", self.verdict),
            None => self.verdict.clone(),
        }
    }

    /// The row with the run's errors counted.
    pub fn with_diags(self, diags: Diags) -> Row {
        Row {
            diags: Some(diags),
            ..self
        }
    }
}

pub type Rows = BTreeMap<Key, Row>;

/// A front-end change can turn an unsupported program into a wrong rejection.
/// Unbuilt runtime rows have already passed the checker and can be expensive to run.
pub fn unbuilt_checks(rows: &Rows) -> BTreeSet<String> {
    rows.iter()
        .filter(|(key, row)| {
            key.stage == "check" && key.config == "next" && row.verdict == "unbuilt"
        })
        .map(|(key, _)| key.case.clone())
        .collect()
}

/// Lower is better; verdicts of one rank differ in kind, not in how bad they are.
pub fn rank(verdict: &str) -> u8 {
    match verdict {
        "pass" => 0,
        "error-typed" => 1,
        "unbuilt" | "not-run" => 2,
        "crash" | "timeout" => 4,
        _ => 3,
    }
}

pub fn parse(text: &str) -> Result<Rows, String> {
    let mut rows = BTreeMap::new();
    for (n, line) in text.lines().enumerate() {
        if n == 0 && (line == HEADER || line == HEADER_DIAGS) || line.is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.splitn(6, '\t').collect();
        let [case, stage, config, verdict, ..] = cols[..] else {
            return Err(format!("line {}: wanted `{HEADER}`", n + 1));
        };
        let key = Key::new(case, stage, config);
        let diags = match cols.get(5).filter(|c| !c.is_empty()) {
            None => None,
            Some(c) => Some(
                Diags::parse(c)
                    .ok_or_else(|| format!("line {}: `{c}` is not a count and its codes", n + 1))?,
            ),
        };
        let row = Row {
            verdict: verdict.to_string(),
            note: cols.get(4).unwrap_or(&"").to_string(),
            diags,
        };
        if rows.insert(key.clone(), row).is_some() {
            return Err(format!("line {}: {key} is listed twice", n + 1));
        }
    }
    Ok(rows)
}

pub fn render(rows: &Rows) -> String {
    let counted = rows.values().any(|r| r.diags.is_some());
    let mut out = format!("{}\n", if counted { HEADER_DIAGS } else { HEADER });
    for (k, r) in rows {
        let Key {
            case,
            stage,
            config,
        } = k;
        out += &format!("{case}\t{stage}\t{config}\t{}\t{}", r.verdict, r.note);
        if counted {
            let diags = r.diags.as_ref().map(Diags::to_string);
            out += &format!("\t{}", diags.unwrap_or_default());
        }
        out += "\n";
    }
    out
}

/// The checked-in ledger accepts an omitted empty note. Keep the spelling of
/// existing rows and avoid adding trailing whitespace on new and changed ones.
/// Run artifacts still use the full rectangular TSV from `render`.
fn updated(previous: &str, rows: &Rows) -> String {
    let old: BTreeSet<_> = previous.lines().collect();
    let mut out = String::with_capacity(previous.len());
    for line in render(rows).lines() {
        if old.contains(line) {
            out.push_str(line);
        } else {
            out.push_str(line.trim_end_matches('\t'));
        }
        out.push('\n');
    }
    out
}

pub fn write_ledger(path: &Path, rows: &Rows) -> std::io::Result<()> {
    let previous = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(err),
    };
    crate::artifact::write(path, updated(&previous, rows))
}

pub fn read(path: &Path) -> Rows {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    parse(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// How one row's run compares with its listed row. Of one verdict, a run whose errors grew is
/// worse and one whose errors fell, with no new code, is better; a row with no count yet takes
/// the run's.
#[derive(Debug, PartialEq, Eq)]
pub enum Change {
    Same,
    /// Better, or a passing row not listed yet: written back.
    Better,
    /// Worse, a different verdict of the same rank, or a new row that doesn't pass.
    Worse,
}

/// The listed row `key` is held to: its own, or with none a row of its case that timed out. A
/// step that timed out ran none after it, so those forms were recorded by its verdict; a step
/// near its budget lets them run on a quieter machine, and their timeout is no worse.
pub fn baseline<'a>(listed: &'a Rows, key: &Key) -> Option<&'a Row> {
    let case =
        (listed.range(Key::new(&key.case, "", "")..)).take_while(|(k, _)| k.case == key.case);
    listed
        .get(key)
        .or_else(|| case.map(|(_, r)| r).find(|r| r.verdict == "timeout"))
}

pub fn compare(listed: Option<&Row>, got: &Row) -> Change {
    match listed {
        Some(l) if l.verdict == got.verdict => match (&l.diags, &got.diags) {
            (Some(was), Some(now)) if now.grew_from(was) => Change::Worse,
            (Some(was), Some(now)) if now != was => Change::Better,
            _ => Change::Same,
        },
        // This also covers a backend that inherited the interpreter's timeout.
        Some(l) if l.verdict == "timeout" && rank(&got.verdict) > rank("unbuilt") => Change::Worse,
        Some(l) if rank(&got.verdict) < rank(&l.verdict) => Change::Better,
        None if got.verdict == "pass" => Change::Better,
        _ => Change::Worse,
    }
}

/// [`compare`] in a run that must find every result listed (`total`, CI's sharded run): there a
/// result with no row is worse, whatever it is, so the ledger stays total.
pub fn compare_in(listed: Option<&Row>, got: &Row, total: bool) -> Change {
    match listed {
        None if total => Change::Worse,
        _ => compare(listed, got),
    }
}

/// The finding for a result `got` with no row: the local run that records it.
pub fn unlisted(key: &Key, got: &Row) -> String {
    format!(
        "{key}: no row -> {}: {}; `cargo xtask cases --cxx {}` records it",
        got.verdict, got.note, key.case
    )
}

/// The listed rows a run settles but did not give: rows of a case no longer on disk, or a
/// (stage, config) a case it ran no longer has. `covers` says which rows the run could have
/// given; a filtered run (some cases, or no C++) leaves every other row alone.
pub fn gone(listed: &Rows, got: &Rows, covers: impl Fn(&Key) -> bool) -> Vec<Key> {
    (listed.keys())
        .filter(|k| covers(k) && !got.contains_key(*k))
        .cloned()
        .collect()
}

/// The rows `tests/debt.toml` lets get worse: each `item = "status: CASE STAGE CONFIG"`. The
/// ledger's other checks (shape, expiry) are `cargo xtask arch`'s.
pub fn owed(ledger: &str) -> BTreeSet<Key> {
    ledger_keys(ledger, "status:")
}

/// A transient timeout can be tolerated during a run without weakening the
/// recorded baseline. Only status debt can authorize a worse ledger entry.
pub fn excused_timeouts(ledger: &str, listed: &Rows, got: &Rows) -> BTreeSet<Key> {
    ledger_keys(ledger, "timeout:")
        .into_iter()
        .filter(|k| listed.contains_key(k) && got.get(k).is_some_and(|r| r.verdict == "timeout"))
        .collect()
}

fn ledger_keys(ledger: &str, prefix: &str) -> BTreeSet<Key> {
    (ledger_items(ledger).iter())
        .filter_map(|v| v.strip_prefix(prefix))
        .filter_map(|v| match v.split_whitespace().collect::<Vec<_>>()[..] {
            [case, stage, config] => Some(Key::new(case, stage, config)),
            _ => None,
        })
        .collect()
}

/// What each row of a `tests/debt.toml` text lets stay worse: its `item`, or each of its
/// `items` (`a; b`), as xtask's ledger check reads them.
pub fn ledger_items(ledger: &str) -> Vec<String> {
    let value = |l: &str, k: &str| {
        let v = l.strip_prefix(k)?.trim_start().strip_prefix('=')?.trim();
        Some(v.strip_prefix('"')?.strip_suffix('"')?.to_string())
    };
    (ledger.lines().map(str::trim))
        .flat_map(|l| match (value(l, "item"), value(l, "items")) {
            (Some(v), _) => vec![v],
            (_, Some(v)) => v.split(';').map(|s| s.trim().to_string()).collect(),
            _ => Vec::new(),
        })
        .collect()
}

/// The rows `new` holds worse than `old` that `owed` doesn't name. A row only one side has is
/// no regression: a new case may start failing, and a deleted case takes its rows with it.
pub fn worsened(old: &Rows, new: &Rows, owed: &BTreeSet<Key>) -> Vec<Key> {
    (new.iter())
        .filter(|(k, r)| {
            old.get(*k)
                .is_some_and(|o| compare(Some(o), r) == Change::Worse)
        })
        .filter(|(k, _)| !owed.contains(*k))
        .map(|(k, _)| k.clone())
        .collect()
}

/// `listed` with the runs in `got` written over it: better rows always, worse ones when
/// `bless` or `owed` names them, and the `gone` rows dropped. Each is held to its
/// [`baseline`], so a form that runs beside a timed-out step records its own row. A same-verdict row takes the
/// new note.
pub fn merge(listed: &Rows, got: &Rows, gone: &[Key], bless: bool, owed: &BTreeSet<Key>) -> Rows {
    let mut out = listed.clone();
    for (key, row) in got {
        if bless || owed.contains(key) || compare(baseline(listed, key), row) != Change::Worse {
            out.insert(key.clone(), row.clone());
        }
    }
    // A case with a refused worse row keeps its other rows: a check that now times out makes
    // no run rows, and that must not erase the run rows it had.
    let refused: BTreeSet<&str> = (got.iter())
        .filter(|(k, r)| {
            !bless && !owed.contains(*k) && compare(baseline(listed, k), r) == Change::Worse
        })
        .map(|(k, _)| k.case.as_str())
        .collect();
    for key in gone.iter().filter(|k| !refused.contains(k.case.as_str())) {
        out.remove(key);
    }
    out
}

/// One verdict per case, for a person or an older list: the first row that doesn't pass in
/// stage and config order, else `pass`.
pub fn by_case(rows: &Rows) -> BTreeMap<&str, &Row> {
    let mut out: BTreeMap<&str, &Row> = BTreeMap::new();
    for (k, r) in rows {
        let slot = out.entry(k.case.as_str()).or_insert(r);
        if slot.verdict == "pass" && r.verdict != "pass" {
            *slot = r;
        }
    }
    out
}

/// The first of `ids` listed with no C++ row though it runs, or with no row at all (a new
/// case): a front-end run leaves it so, and CI's full run, which needs every row, refuses it.
pub fn without_cxx<'a>(listed: &Rows, ids: impl IntoIterator<Item = &'a String>) -> Option<String> {
    let lacks = |id: &&String| {
        let rows: Vec<&Key> = (listed.range(Key::new(id, "", "")..))
            .map(|(k, _)| k)
            .take_while(|k| &k.case == *id)
            .collect();
        let runs = rows.iter().any(|k| k.stage == "run");
        rows.is_empty() || runs && !rows.iter().any(|k| k.stage == "run" && k.config == "cpp")
    };
    ids.into_iter().find(lacks).cloned()
}

/// The cases whose every row passes.
pub fn passing(rows: &Rows) -> BTreeSet<String> {
    (by_case(rows).into_iter())
        .filter(|(_, r)| r.verdict == "pass")
        .map(|(c, _)| c.to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(s: &str) -> Row {
        Row::new(s, "")
    }

    fn key(case: &str, config: &str) -> Key {
        Key::new(case, "run", config)
    }

    #[test]
    fn unbuilt_checks_skip_runtime_only_failures() {
        let rows =
            parse("a\tcheck\tnext\tunbuilt\nb\tcheck\tnext\tpass\nb\trun\tinterp\tunbuilt\n")
                .unwrap();
        assert_eq!(unbuilt_checks(&rows), BTreeSet::from(["a".into()]));
    }

    #[test]
    fn a_row_worsens_only_where_both_sides_have_it() {
        let old: Rows = [
            (key("a", "interp"), row("pass")),
            (key("b", "interp"), row("pass")),
        ]
        .into();
        let new: Rows = [
            (key("a", "interp"), row("wrong-output")),
            (key("b", "interp"), row("crash")),
            (key("c", "interp"), row("crash")),
        ]
        .into();
        let owed = BTreeSet::from([key("b", "interp")]);
        assert_eq!(worsened(&old, &new, &owed), [key("a", "interp")]);
    }

    #[test]
    fn a_timeout_allows_new_passes_but_cannot_authorize_a_wrong_result() {
        let check = Key::new("a", "check", "next");
        let listed: Rows = [(check.clone(), row("timeout"))].into();
        let got: Rows = [
            (check.clone(), row("timeout")),
            (key("a", "engine"), row("pass")),
            (key("a", "cpp"), row("wrong-trap")),
        ]
        .into();
        let merged = merge(&listed, &got, &[], false, &BTreeSet::new());
        assert_eq!(merged[&key("a", "engine")], row("pass"));
        assert!(!merged.contains_key(&key("a", "cpp")));
        let rejected = Rows::from([(check.clone(), row("wrong-reject"))]);
        assert_eq!(worsened(&listed, &rejected, &BTreeSet::new()), [check]);
        assert_eq!(
            merge(&listed, &rejected, &[], false, &BTreeSet::new()),
            listed
        );
    }

    #[test]
    fn a_form_after_a_step_that_timed_out_is_held_to_its_timeout() {
        let check = Key::new("a", "check", "next");
        let listed: Rows = [
            (check.clone(), row("timeout")),
            (key("b", "x"), row("pass")),
        ]
        .into();
        let held = |k: &Key, v: &str| compare(baseline(&listed, k), &row(v));
        assert_eq!(held(&key("a", "engine"), "timeout"), Change::Same);
        assert_eq!(held(&key("a", "engine"), "wrong-output"), Change::Worse);
        assert_eq!(held(&key("b", "engine"), "timeout"), Change::Worse);
        assert_eq!(held(&key("c", "engine"), "timeout"), Change::Worse);
        assert_eq!(baseline(&listed, &check), listed.get(&check));
    }

    #[test]
    fn a_case_that_got_worse_keeps_the_rows_it_no_longer_makes() {
        let check = Key::new("a", "check", "next");
        let listed: Rows = [
            (check.clone(), row("pass")),
            (key("a", "interp"), row("pass")),
        ]
        .into();
        let got: Rows = [(check.clone(), row("timeout"))].into();
        let gone = gone(&listed, &got, |_| true);
        assert_eq!(merge(&listed, &got, &gone, false, &BTreeSet::new()), listed);
        let blessed = merge(&listed, &got, &gone, true, &BTreeSet::new());
        assert_eq!(blessed, [(check, row("timeout"))].into());
    }

    #[test]
    fn a_verdict_is_better_only_by_rank() {
        let better = [
            ("wrong-reject", "pass"),
            ("timeout", "unbuilt"),
            ("split", "not-run"),
        ];
        for (was, now) in better {
            assert_eq!(
                compare(Some(&row(was)), &row(now)),
                Change::Better,
                "{was} -> {now}"
            );
        }
        let worse = [
            ("pass", "unbuilt"),
            ("wrong-reject", "wrong-output"),
            ("pass", "split"),
        ];
        for (was, now) in worse {
            assert_eq!(
                compare(Some(&row(was)), &row(now)),
                Change::Worse,
                "{was} -> {now}"
            );
        }
        assert_eq!(
            compare(Some(&row("unbuilt")), &Row::new("unbuilt", "other")),
            Change::Same
        );
        assert_eq!(compare(None, &row("pass")), Change::Better);
        assert_eq!(compare(None, &row("unbuilt")), Change::Worse);
    }

    #[test]
    fn a_total_run_refuses_any_result_with_no_row() {
        assert_eq!(compare_in(None, &row("pass"), true), Change::Worse);
        assert_eq!(compare_in(None, &row("pass"), false), Change::Better);
        assert_eq!(
            compare_in(Some(&row("pass")), &row("pass"), true),
            Change::Same
        );
        let line = unlisted(&key("a/b.cp", "cpp"), &row("pass"));
        assert!(line.contains("no row -> pass"), "{line}");
        assert!(
            line.ends_with("`cargo xtask cases --cxx a/b.cp` records it"),
            "{line}"
        );
    }

    #[test]
    fn a_merge_writes_back_only_what_got_better_unless_blessed() {
        let h = HEADER;
        let listed = parse(&format!(
            "{h}\na\trun\tinterp\tpass\t\nb\trun\tengine\tsplit\tx\nc\trun\tinterp\tunbuilt\tx\n"
        ))
        .unwrap();
        let got: Rows = [
            ("a", "interp", "unbuilt"),
            ("b", "engine", "pass"),
            ("d", "cpp", "pass"),
        ]
        .into_iter()
        .map(|(c, cfg, v)| (key(c, cfg), row(v)))
        .collect();
        let gone = gone(&listed, &got, |k| k.case != "a" && k.case != "b");
        assert_eq!(gone, [key("c", "interp")]);
        let merged = merge(&listed, &got, &gone, false, &BTreeSet::new());
        assert_eq!(
            render(&merged),
            format!("{h}\na\trun\tinterp\tpass\t\nb\trun\tengine\tpass\t\nd\trun\tcpp\tpass\t\n")
        );
        let blessed = merge(&listed, &got, &[], true, &BTreeSet::new());
        assert_eq!(blessed[&key("a", "interp")].verdict, "unbuilt");
        assert_eq!(parse(&render(&blessed)).unwrap(), blessed);
    }

    fn counted(note: &str, count: usize, codes: &[&str]) -> Row {
        let codes = codes.iter().map(|c| c.to_string()).collect();
        Row::new("reject", note).with_diags(Diags { count, codes })
    }

    #[test]
    fn more_errors_or_a_new_code_behind_the_same_verdict_is_worse() {
        let was = counted("E0501: x", 2, &["E0302", "E0501"]);
        let held = |now: &Row| compare(Some(&was), now);
        assert_eq!(
            held(&counted("E0501: x", 2, &["E0302", "E0501"])),
            Change::Same
        );
        assert_eq!(
            held(&counted("E0501: x", 6, &["E0302", "E0501"])),
            Change::Worse
        );
        assert_eq!(
            held(&counted("E0501: x", 2, &["E0501", "E0806"])),
            Change::Worse
        );
        assert_eq!(
            held(&counted("E0501: x", 1, &["E0302", "E0806"])),
            Change::Worse
        );
        assert_eq!(held(&counted("E0501: y", 1, &["E0501"])), Change::Better);
        assert_eq!(
            compare(Some(&Row::new("reject", "E0501: x")), &was),
            Change::Same
        );
        assert_eq!(
            compare(Some(&was), &Row::new("reject", "E0501: x")),
            Change::Same
        );
    }

    #[test]
    fn a_counted_ledger_reads_back_as_written() {
        let rows: Rows = [
            (
                key("a", "next"),
                counted("E0501: x", 4, &["E0302", "E0501"]),
            ),
            (key("b", "next"), row("pass")),
        ]
        .into();
        let text = render(&rows);
        assert!(text.starts_with(&format!("{HEADER_DIAGS}\n")), "{text}");
        assert!(
            text.contains("\treject\tE0501: x\t4 E0302 E0501\n"),
            "{text}"
        );
        assert!(text.contains("\tpass\t\t\n"), "{text}");
        assert_eq!(parse(&text).unwrap(), rows);
        assert!(parse("a\tcheck\tnext\treject\tx\tmany\n").is_err());
        assert!(parse("a\tcheck\tnext\treject\tx\t2 E1  E2\n").is_err());
    }

    #[test]
    fn a_case_reads_as_its_first_row_that_does_not_pass() {
        let rows: Rows = [
            (key("a", "cpp"), row("pass")),
            (key("a", "engine"), row("split")),
            (key("a", "interp"), row("wrong-output")),
            (key("b", "interp"), row("pass")),
        ]
        .into_iter()
        .collect();
        let cases = by_case(&rows);
        assert_eq!(cases["a"].verdict, "split");
        assert_eq!(cases["b"].verdict, "pass");
    }

    #[test]
    fn a_changed_case_with_no_cpp_row_wants_cpp_built() {
        let rows = parse(
            "a.cp\tcheck\tnext\tpass\t\nb.cp\tcheck\tnext\tpass\t\nb.cp\trun\tinterp\tpass\t\n\
             c.cp\tcheck\tnext\tpass\t\nc.cp\trun\tcpp\tpass\t\nc.cp\trun\tinterp\tpass\t\n",
        )
        .unwrap();
        let first = |ids: &[&str]| {
            without_cxx(
                &rows,
                &ids.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            )
        };
        assert_eq!(
            first(&["a.cp", "c.cp"]),
            None,
            "a reject case has no run rows to build"
        );
        assert_eq!(first(&["a.cp", "b.cp"]).as_deref(), Some("b.cp"));
        assert_eq!(
            first(&["c.cp", "a.c"]).as_deref(),
            Some("a.c"),
            "a new case has no row"
        );
        assert_eq!(first(&["b.cp2"]).as_deref(), Some("b.cp2"));
    }

    #[test]
    fn a_focused_update_preserves_both_spellings_of_an_empty_note() {
        let before = format!("{HEADER}\na\tcheck\tnext\tpass\nb\tcheck\tnext\tpass\t\nc\tcheck\tnext\tunbuilt\ta lint\n");
        let mut rows = parse(&before).unwrap();
        rows.insert(Key::new("c", "check", "next"), Row::new("pass", ""));
        let after = updated(&before, &rows);
        assert_eq!(after, before.replace("unbuilt\ta lint", "pass"));
        assert_eq!(parse(&after).unwrap(), rows);
        assert_eq!(updated(&after, &rows), after);
    }

    #[test]
    fn truncated_notes_do_not_end_in_whitespace() {
        let prefix = "x".repeat(159);
        let detail = format!("{prefix} more");
        assert_eq!(Row::new("pass", &detail).note, prefix);
    }

    #[test]
    fn a_row_listed_twice_or_cut_short_is_refused() {
        assert!(parse("a\trun\tinterp\tpass\t\na\trun\tinterp\tpass\t\n")
            .unwrap_err()
            .contains("twice"));
        assert!(parse("a\trun\n").is_err());
        assert_eq!(Row::new("wrong-error", "x\ty\nmore").note, "x y");
    }

    #[test]
    fn timeout_debt_only_excuses_the_named_timeout_and_preserves_passes() {
        let ledger = r#"items = "timeout: a check next; timeout: b check next""#;
        let check = Key::new("a", "check", "next");
        let engine = key("a", "engine");
        let listed = Rows::from([(check.clone(), row("pass")), (engine.clone(), row("pass"))]);
        let got = Rows::from([(check.clone(), row("timeout"))]);
        assert_eq!(
            excused_timeouts(ledger, &listed, &got),
            BTreeSet::from([check.clone()])
        );
        let missing = gone(&listed, &got, |_| true);
        assert_eq!(merge(&listed, &got, &missing, false, &owed(ledger)), listed);
        let rejected = Rows::from([
            (check.clone(), row("wrong-reject")),
            (engine, row("timeout")),
            (Key::new("b", "check", "next"), row("timeout")),
        ]);
        assert!(excused_timeouts(ledger, &listed, &rejected).is_empty());
        assert_eq!(worsened(&listed, &rejected, &owed(ledger)).len(), 2);
    }

    #[test]
    fn a_debt_row_lets_its_status_row_get_worse() {
        let ledger = "# x\n[[debt]]\nitem = \"status: a.cp run engine\"\nitem = \"other\"\n";
        let owed = owed(ledger);
        assert_eq!(
            owed.iter().collect::<Vec<_>>(),
            [&Key::new("a.cp", "run", "engine")]
        );
        let listed = parse(&format!(
            "{HEADER}\na.cp\trun\tengine\tpass\t\nb.cp\trun\tengine\tpass\t\n"
        ))
        .unwrap();
        let got: Rows = [("a.cp", "split"), ("b.cp", "split")]
            .into_iter()
            .map(|(c, v)| (Key::new(c, "run", "engine"), Row::new(v, "")))
            .collect();
        let merged = merge(&listed, &got, &[], false, &owed);
        assert_eq!(merged[&Key::new("a.cp", "run", "engine")].verdict, "split");
        assert_eq!(merged[&Key::new("b.cp", "run", "engine")].verdict, "pass");
    }
}
