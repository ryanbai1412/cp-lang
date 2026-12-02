//! `cargo xtask ci-wall`: the blocking workflow's own wall time (start to last update) for its
//! recent finished runs, appended to `plan/next/ci-wall.tsv`; it fails when the newest finished
//! run took 10 minutes or more (check ci.wall). Cancelled runs are skipped: they measure nothing.
use std::path::Path;

pub const TREND: &str = "plan/next/ci-wall.tsv";
const HEADER: &str = "run\tcommit\tconclusion\tseconds";
const BUDGET_S: i64 = 600;

/// Seconds since the epoch of an RFC 3339 UTC stamp, `2026-12-01T09:11:33Z`.
pub fn epoch(stamp: &str) -> Option<i64> {
    let n = |r: std::ops::Range<usize>| stamp.get(r)?.parse::<i64>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let (hh, mm, ss) = (n(11..13)?, n(14..16)?, n(17..19)?);
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hh * 3600 + mm * 60 + ss)
}

/// `id, commit, conclusion, seconds` rows from `gh`'s tab-separated runs, newest first.
fn rows(tsv: &str) -> Vec<(String, String, String, i64)> {
    (tsv.lines())
        .filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            let [id, sha, conclusion, start, end] = c[..] else {
                return None;
            };
            let secs = epoch(end)? - epoch(start)?;
            Some((id.into(), sha.into(), conclusion.into(), secs))
        })
        .collect()
}

pub fn main(root: &Path, _args: &[String]) -> bool {
    let jq = r#".[] | select(.status=="completed" and .conclusion!="cancelled") | [.databaseId, .headSha[0:9], .conclusion, .startedAt, .updatedAt] | @tsv"#;
    let Some(tsv) = crate::output(
        root,
        "gh",
        &[
            "run",
            "list",
            "--workflow",
            "ci.yml",
            "--branch",
            "main",
            "--limit",
            "40",
            "--json",
            "databaseId,headSha,conclusion,status,startedAt,updatedAt",
            "--jq",
            jq,
        ],
    ) else {
        eprintln!("ci-wall: gh run list failed");
        return false;
    };
    let runs = rows(&tsv);
    let path = root.join(TREND);
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let known: std::collections::BTreeSet<&str> = old
        .lines()
        .skip(1)
        .filter_map(|l| l.split('\t').next())
        .collect();
    let mut text = if old.is_empty() {
        format!("{HEADER}\n")
    } else {
        old.clone()
    };
    for (id, sha, c, s) in runs.iter().rev().filter(|r| !known.contains(r.0.as_str())) {
        text += &format!("{id}\t{sha}\t{c}\t{s}\n");
    }
    if text != old && crate::artifact::write(&path, &text).is_err() {
        return false;
    }
    let Some((id, sha, c, s)) = runs.first() else {
        eprintln!("ci-wall: no finished ci.yml run");
        return false;
    };
    println!(
        "ci-wall: newest run {id} ({sha}, {c}) took {}m{:02}s (budget {}m)",
        s / 60,
        s % 60,
        BUDGET_S / 60
    );
    *s < BUDGET_S
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_takes_its_start_to_its_last_update() {
        assert_eq!(epoch("1970-01-02T00:00:01Z"), Some(86_401));
        let r = rows("4\tabc\tfailure\t2026-12-01T09:11:33Z\t2026-12-01T09:18:58Z\nbad\n");
        assert_eq!(r, [("4".into(), "abc".into(), "failure".into(), 445)]);
    }
}
