//! `cpl-cases health`: whether the last case run's signals can be trusted (signals.md 7b), as
//! JSON lines: the run's `cpl-id/1` (and `cpl-stale/1` when another build made it), each case
//! past [`NEAR`] of its time limit (`cpl-margin/1`, slowest first), each case whose verdict
//! moved between two runs of one build (`cpl-flaky/1`), then `cpl-end/1`. Spec rules no case
//! cites are arch's `rule-uncovered`. A flaky row stops counting as a regression only through a
//! `tests/debt.toml` row, the one escape from a ratchet.
use crate::triage::quote;

/// A case past this share of its limit is listed before it flakes.
pub const NEAR: f64 = 0.5;
/// The flaky cases a run saw, beside its rows.
pub const FLAKY: &str = "flaky.jsonl";

/// A `cpl-flaky/1` record: `case`'s verdicts `was` then `now` under one build, seen by `how`:
/// `audit` (a kept verdict rerun) or `load` (a listed pass that timed out on a full machine and
/// passed alone).
pub fn flaky(case: &str, how: &str, was: &str, now: &str) -> String {
    format!(
        "{{\"schema\":\"cpl-flaky/1\",\"case\":{},\"how\":{},\"was\":{},\"now\":{}}}",
        quote(case),
        quote(how),
        quote(was),
        quote(now)
    )
}

/// What one run left: its `id.txt` line, `times.tsv` (`ID<TAB>MS`) and `flaky.jsonl`.
pub struct Run<'a> {
    pub id: &'a str,
    pub times: &'a str,
    pub flaky: &'a str,
}

/// The report on `run` against the checkout's build `now` and a case's limit `limit_ms`, at
/// most `rows` margin records.
pub fn report(run: &Run, now: &str, limit_ms: u64, rows: usize) -> Vec<String> {
    let mut out = vec![run.id.trim().to_string()];
    out.extend(crate::ident::stale(run.id, now, "cargo xtask cases"));
    let mut near: Vec<(u64, &str)> = (run.times.lines())
        .filter_map(|l| l.split_once('\t'))
        .filter_map(|(id, ms)| Some((ms.trim().parse().ok()?, id)))
        .filter(|&(ms, _)| ms as f64 >= NEAR * limit_ms as f64)
        .collect();
    near.sort_by(|a, b| b.cmp(a));
    for &(ms, id) in near.iter().take(rows) {
        out.push(format!(
            "{{\"schema\":\"cpl-margin/1\",\"case\":{},\"ms\":{ms},\"limit_ms\":{limit_ms},\"share\":{:.2}}}",
            quote(id),
            ms as f64 / limit_ms as f64
        ));
    }
    let flaky: Vec<&str> = (run.flaky.lines())
        .filter(|l| l.contains("\"schema\":\"cpl-flaky/1\""))
        .collect();
    out.extend(flaky.iter().map(|l| l.to_string()));
    let next = match (flaky.first(), near.first()) {
        (Some(_), _) => "cargo xtask why CASE: the flaky case's rows and a rerun alone",
        (None, Some(_)) => "cargo xtask perf CASE --by stage: where a near case's time goes",
        (None, None) => "",
    };
    out.push(format!(
        "{{\"schema\":\"cpl-end/1\",\"records\":{},\"near\":{},\"dropped\":{},\"flaky\":{},\"next\":{}}}",
        out.len() - 1,
        near.len(),
        near.len().saturating_sub(rows),
        flaky.len(),
        quote(next)
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// check signals.health: a planted flaky case is listed, a case at 60% of its limit is a
    /// margin row and one at 10% is not, and a run of another build is labelled stale.
    #[test]
    fn a_planted_flaky_case_and_a_near_case_are_listed() {
        let id = "{\"schema\":\"cpl-id/1\",\"build\":\"old\"}";
        let planted = flaky("core-01/a.cp", "audit", "pass", "fail");
        let run = Run {
            id,
            times: "core-01/near.cp\t6000\ncore-01/far.cp\t1000\n",
            flaky: &planted,
        };
        let out = report(&run, "old", 10_000, 10);
        assert_eq!(out.len(), 4, "{out:#?}");
        assert!(out[1].contains("\"case\":\"core-01/near.cp\"") && out[1].contains("0.60"));
        assert_eq!(out[2], planted);
        assert!(
            out[3].contains("\"near\":1") && out[3].contains("\"flaky\":1"),
            "{}",
            out[3]
        );
        let stale = report(&run, "new", 10_000, 10);
        assert!(stale[1].contains("cpl-stale/1"), "{stale:#?}");
    }
}
