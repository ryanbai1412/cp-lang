//! Check bench.corpus-front: the front end's p95 and max time a case, over every case a warm
//! worker compiled, against their budgets. A run writes `front.tsv` ([`rows`]); `cpl-cases
//! front` reads one or more ([`parse`]) and fails unless every case is timed and within.

use super::{judge, Ask, Ended, Worker, LIMIT};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The budgets, in ms: the p95 and the max must each stay under theirs.
pub const FRONT_MS: (u64, u64) = (100, 500);

/// One case's row: its time in ms, or `None` when its worker died untimed.
pub type Row = (Option<u64>, String);

/// Compile the same run cases as conformance, including their companion files.
/// Collect directly from this invocation, without consulting the status or verdict cache.
pub fn measure(cases: &[(String, PathBuf)]) -> Vec<Row> {
    super::parallel::parallel(cases, |(id, path)| {
        let text = std::fs::read_to_string(path).unwrap();
        // The runner diagnoses malformed headers and unsupported tools before compilation.
        let (_, ask, tool) = judge::request(&text).ok()?;
        if ask != Ask::Run || judge::limit_of(&text) != LIMIT {
            return None;
        }
        let time = match judge::with_files(path, &text, |at| {
            (!judge::needs_judge_stack(at, &text, tool))
                .then(|| compile(at, &crate::header_input(&text)))
        }) {
            Ok(ms) => ms?,
            Err(row) => {
                eprintln!("{id}: {}", row.detail);
                None
            }
        };
        Some((time, id.clone()))
    })
    .into_iter()
    .flatten()
    .collect()
}

fn compile(path: &Path, input: &[u8]) -> Option<u64> {
    thread_local! {
        static WORKER: std::cell::RefCell<Option<Worker>> = const { std::cell::RefCell::new(None) };
    }
    let dir = super::worker::forms_dir(input);
    let time = WORKER.with_borrow_mut(|slot| {
        let worker = slot.get_or_insert_with(|| Worker::with_args(LIMIT, &["--front-only".into()]));
        if !matches!(worker.finished(path, &dir), Ended::Done) {
            *slot = None;
            return None;
        }
        std::fs::read_to_string(dir.join(super::FRONT_MS))
            .ok()?
            .parse()
            .ok()
    });
    let _ = std::fs::remove_dir_all(dir);
    time
}

/// Front-end times over some cases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Front {
    /// The cases timed.
    pub cases: usize,
    /// The cases compiled with no time: each one could be the max, so none may be left.
    pub untimed: usize,
    pub p95: u64,
    pub max: u64,
}

/// `front.tsv`'s text: `ID<TAB>MS` per timed case, slowest first, then `ID<TAB>-` per untimed.
pub fn rows(rows: &[Row]) -> String {
    let mut timed: Vec<&Row> = rows.iter().filter(|r| r.0.is_some()).collect();
    timed.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut untimed: Vec<&Row> = rows.iter().filter(|r| r.0.is_none()).collect();
    untimed.sort_by(|a, b| a.1.cmp(&b.1));
    (timed.into_iter().chain(untimed))
        .map(|(ms, id)| match ms {
            Some(ms) => format!("{id}\t{ms}\n"),
            None => format!("{id}\t-\n"),
        })
        .collect()
}

/// The rows of `front.tsv` texts, one per case: a case in two (a rerun shard) keeps its slower
/// time, and untimed beats any time. A line that is neither is an error.
pub fn parse_all<'a>(texts: impl IntoIterator<Item = &'a str>) -> Result<Vec<Row>, String> {
    let mut by_id: BTreeMap<String, Option<u64>> = BTreeMap::new();
    for line in texts.into_iter().flat_map(str::lines) {
        let ms = match line.split_once('\t') {
            Some((id, "-")) => (id, None),
            Some((id, n)) => match n.trim().parse() {
                Ok(n) => (id, Some(n)),
                Err(_) => return Err(format!("`{line}` is not ID<TAB>MS or ID<TAB>-")),
            },
            None => return Err(format!("`{line}` is not ID<TAB>MS or ID<TAB>-")),
        };
        let slot = by_id.entry(ms.0.to_string()).or_insert(Some(0));
        *slot = match (*slot, ms.1) {
            (Some(a), Some(b)) => Some(a.max(b)),
            _ => None,
        };
    }
    Ok(by_id.into_iter().map(|(id, ms)| (ms, id)).collect())
}

/// [`parse_all`] of one text, dropping lines it can't read (a run's own summary line).
pub fn parse(text: &str) -> Vec<Row> {
    parse_all(text.lines().filter(|l| parse_all([*l]).is_ok())).unwrap_or_default()
}

impl Front {
    /// The p95 and max of the timed rows, or `None` for no row.
    pub fn of(rows: &[Row]) -> Option<Front> {
        let mut sorted: Vec<u64> = rows.iter().filter_map(|r| r.0).collect();
        sorted.sort_unstable_by(|a, b| b.cmp(a));
        let untimed = rows.len() - sorted.len();
        if rows.is_empty() {
            return None;
        }
        Some(Front {
            cases: sorted.len(),
            untimed,
            p95: sorted.get(sorted.len() / 20).copied().unwrap_or(0),
            max: sorted.first().copied().unwrap_or(0),
        })
    }

    /// Whether the p95 or the max is at or over its budget.
    pub fn over(&self) -> bool {
        self.p95 >= FRONT_MS.0 || self.max >= FRONT_MS.1
    }

    /// Whether the check passes: every case timed, both measures within budget.
    pub fn passes(&self) -> bool {
        self.untimed == 0 && !self.over()
    }

    /// One line: the measures, each against its budget, and the verdict.
    pub fn line(&self) -> String {
        let (b95, bmax) = FRONT_MS;
        let verdict = match (self.over(), self.untimed) {
            (true, _) => "over".to_string(),
            (false, 0) => "within".to_string(),
            (false, n) => format!("{n} untimed"),
        };
        let untimed = match self.untimed {
            0 => String::new(),
            n => format!(" and {n} untimed"),
        };
        format!(
            "front end: {} cases{untimed}, p95 {} ms (budget {b95}), max {} ms (budget {bmax}): {verdict}",
            self.cases, self.p95, self.max
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn times(ms: &[u64]) -> Vec<Row> {
        ms.iter().map(|&m| (Some(m), format!("c{m}"))).collect()
    }

    #[test]
    fn the_p95_is_the_time_a_twentieth_of_the_cases_reach() {
        let ms: Vec<u64> = (1..=40).collect();
        let f = Front::of(&times(&ms)).unwrap();
        assert_eq!((f.cases, f.p95, f.max), (40, 38, 40));
        assert_eq!(Front::of(&[]), None);
    }

    #[test]
    fn a_corpus_is_over_when_either_measure_reaches_its_budget() {
        let within = Front::of(&times(&[10; 40])).unwrap();
        assert!(within.passes());
        assert!(within.line().ends_with(": within"), "{}", within.line());
        let mut slow_tail = vec![10; 39];
        slow_tail.push(FRONT_MS.1);
        assert!(!Front::of(&times(&slow_tail)).unwrap().passes());
        let slow_p95 = Front::of(&times(&[FRONT_MS.0; 40])).unwrap();
        assert!(!slow_p95.passes());
        assert!(slow_p95.line().ends_with(": over"), "{}", slow_p95.line());
    }

    #[test]
    fn an_untimed_case_fails_the_check_however_fast_the_rest() {
        let mut rows = times(&[10; 40]);
        rows.push((None, "died".into()));
        let f = Front::of(&rows).unwrap();
        assert_eq!((f.cases, f.untimed), (40, 1));
        assert!(!f.over() && !f.passes());
        assert!(f.line().contains("40 cases and 1 untimed"), "{}", f.line());
    }

    #[test]
    fn rows_read_back_one_per_case_the_slower_or_untimed_kept() {
        let text = rows(&[
            (Some(5), "a".into()),
            (None, "b".into()),
            (Some(9), "c".into()),
        ]);
        assert_eq!(text, "c\t9\na\t5\nb\t-\n");
        let again = parse_all([text.as_str(), "a\t7\nc\t-\n"]).unwrap();
        let want: Vec<Row> = vec![
            (Some(7), "a".into()),
            (None, "b".into()),
            (None, "c".into()),
        ];
        assert_eq!(again, want);
        assert!(parse_all(["a\tslow\n"]).unwrap_err().contains("a\tslow"));
        assert_eq!(
            parse("front end: 2 cases\nb\t3\n"),
            vec![(Some(3), "b".into())]
        );
    }
}
