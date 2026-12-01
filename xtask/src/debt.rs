//! The one escape from a ratchet, `tests/debt.toml`, and the migration's step log,
//! `plan/next/steps.tsv` (plan/next/design/guardrails.md G6; plan/next/migration.md).
//!
//! A debt row names what may stay worse, why, and until when: a date, or the exit of the
//! step it is tied to. A row past either fails, and a row is renewed at most twice. The step
//! log records when each step started and exited; at most one step is open at a time.
use std::collections::BTreeMap;
use std::path::Path;

pub const LEDGER: &str = "tests/debt.toml";
pub const STEPS: &str = "plan/next/steps.tsv";
const STEPS_HEADER: &str = "step\tstarted\texited";
const FIELDS: [&str; 6] = ["item", "reason", "opened", "step", "expires", "renewals"];
const MAX_RENEWALS: u32 = 2;

/// One `[[debt]]` row: its fields and the line it starts on.
#[derive(Debug, Default)]
pub struct Debt {
    pub fields: BTreeMap<String, String>,
    pub line: usize,
}

/// `[[debt]]` tables of `key = "string"` or `renewals = N` lines.
pub fn parse(text: &str) -> Result<Vec<Debt>, String> {
    let mut rows: Vec<Debt> = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        let err = |m: &str| format!("{LEDGER}:{}: {m}", n + 1);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "[[debt]]" {
            rows.push(Debt {
                line: n + 1,
                ..Debt::default()
            });
            continue;
        }
        let (k, v) = line
            .split_once('=')
            .ok_or_else(|| err("expected `key = value`"))?;
        let (k, v) = (k.trim(), v.trim());
        let v = match v.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
            Some(s) => s,
            None if k == "renewals" && v.parse::<u32>().is_ok() => v,
            None => return Err(err("values are one-line strings")),
        };
        if !FIELDS.contains(&k) {
            return Err(err(&format!("unknown field `{k}`")));
        }
        let row = rows
            .last_mut()
            .ok_or_else(|| err("a field before any [[debt]]"))?;
        if row.fields.insert(k.into(), v.into()).is_some() {
            return Err(err(&format!("`{k}` given twice")));
        }
    }
    Ok(rows)
}

/// The steps log: step -> (started, exited), with the rows' order.
pub fn steps(text: &str) -> Result<Vec<(String, String, String)>, String> {
    let mut lines = text.lines();
    match lines.next() {
        None => return Ok(Vec::new()),
        Some(STEPS_HEADER) => {}
        Some(h) => return Err(format!("{STEPS}: header {h:?}, want {STEPS_HEADER:?}")),
    }
    (lines.enumerate())
        .map(|(n, l)| {
            let c: Vec<&str> = l.split('\t').collect();
            match c[..] {
                [s, started, exited] => Ok((s.into(), started.into(), exited.into())),
                _ => Err(format!("{STEPS}:{}: want {STEPS_HEADER:?}", n + 2)),
            }
        })
        .collect()
}

/// What is wrong with the ledger and the steps log on `today` (`YYYY-MM-DD`).
pub fn errors(ledger: &str, steps_text: &str, today: &str) -> Vec<String> {
    let mut out = Vec::new();
    let steps = match steps(steps_text) {
        Ok(s) => s,
        Err(e) => return vec![e],
    };
    let open: Vec<&str> = (steps.iter())
        .filter(|(_, _, exited)| exited.is_empty())
        .map(|(s, _, _)| s.as_str())
        .collect();
    if open.len() > 1 {
        out.push(format!(
            "{STEPS}: {} steps open ({}); at most one",
            open.len(),
            open.join(", ")
        ));
    }
    let exited = |step: &str| (steps.iter()).any(|(s, _, e)| s == step && !e.is_empty());
    let rows = match parse(ledger) {
        Ok(r) => r,
        Err(e) => return [out, vec![e]].concat(),
    };
    for r in rows {
        let at = format!("{LEDGER}:{}", r.line);
        let get = |k: &str| r.fields.get(k).map(String::as_str);
        for k in ["item", "reason", "opened"] {
            if get(k).is_none_or(str::is_empty) {
                out.push(format!("{at}: no `{k}`"));
            }
        }
        match (get("step"), get("expires")) {
            (None, None) => out.push(format!("{at}: neither `step` nor `expires`: debt must end")),
            (Some(s), _) if exited(s) => out.push(format!("{at}: tied to {s}, which has exited")),
            (_, Some(d)) if !is_date(d) => {
                out.push(format!("{at}: `expires` {d:?} is no YYYY-MM-DD"))
            }
            (_, Some(d)) if d < today => out.push(format!("{at}: expired on {d}")),
            _ => {}
        }
        let renewals: u32 = get("renewals").map_or(0, |n| n.parse().unwrap_or(u32::MAX));
        if renewals > MAX_RENEWALS {
            out.push(format!(
                "{at}: renewed {renewals} times (at most {MAX_RENEWALS})"
            ));
        }
    }
    out
}

fn is_date(d: &str) -> bool {
    let b = d.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && (b.iter().enumerate()).all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

/// Today in UTC, `YYYY-MM-DD` (days-to-civil, H. Hinnant).
pub fn today() -> String {
    let secs = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH))
        .map_or(0, |d| d.as_secs()) as i64;
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// The ledger and steps log of the checkout, checked today.
pub fn check(root: &Path) -> Vec<String> {
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap_or_default();
    errors(&read(LEDGER), &read(STEPS), &today())
}

/// `cargo xtask step start|exit STEP`: opens a step (none other may be open), or closes it
/// once `xtask exit STEP` passes.
pub fn step_main(root: &Path, args: &[String]) -> bool {
    let (Some(verb), Some(step)) = (args.first(), args.get(1)) else {
        eprintln!("usage: cargo xtask step start|exit STEP");
        return false;
    };
    let path = root.join(STEPS);
    let mut rows = match steps(&std::fs::read_to_string(&path).unwrap_or_default()) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("step: {e}");
            return false;
        }
    };
    let now = crate::output(root, "date", &["-u", "+%Y-%m-%dT%H:%MZ"]).unwrap_or_default();
    let now = now.trim().to_string();
    match verb.as_str() {
        "start" => {
            if let Some((open, _, _)) = rows.iter().find(|(_, _, e)| e.is_empty()) {
                eprintln!("step: {open} is open; exit it first");
                return false;
            }
            if rows.iter().any(|(s, _, _)| s == step) {
                eprintln!("step: {step} already has a row");
                return false;
            }
            rows.push((step.clone(), now, String::new()));
        }
        "exit" => {
            let Some(row) = rows.iter_mut().find(|(s, _, e)| s == step && e.is_empty()) else {
                eprintln!("step: {step} is not open");
                return false;
            };
            let failures = crate::exit::check(root, step);
            if !failures.is_empty() {
                eprintln!("step: {step}'s exit check fails:");
                failures.iter().for_each(|f| eprintln!("  {f}"));
                return false;
            }
            row.2 = now;
        }
        _ => {
            eprintln!("usage: cargo xtask step start|exit STEP");
            return false;
        }
    }
    let text: String = std::iter::once(STEPS_HEADER.to_string())
        .chain(rows.iter().map(|(s, a, e)| format!("{s}\t{a}\t{e}")))
        .map(|l| l + "\n")
        .collect();
    std::fs::write(&path, text).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEPS_OK: &str = "step\tstarted\texited\np1.1\t2026-12-01T00:00Z\t2026-12-01T01:00Z\np1.2\t2026-12-01T01:00Z\t\n";

    #[test]
    fn debt_must_end_and_may_be_renewed_twice() {
        let row = |extra: &str| {
            format!("[[debt]]\nitem = \"x\"\nreason = \"y\"\nopened = \"2026-12-01\"\n{extra}")
        };
        let errs = |extra: &str| errors(&row(extra), STEPS_OK, "2026-12-05");
        assert_eq!(errs("expires = \"2026-12-09\"\n"), Vec::<String>::new());
        assert_eq!(
            errs("step = \"p1.2\"\nrenewals = 2\n"),
            Vec::<String>::new()
        );
        assert!(errs("")[0].contains("debt must end"));
        assert!(errs("expires = \"2026-12-04\"\n")[0].contains("expired"));
        assert!(errs("step = \"p1.1\"\n")[0].contains("has exited"));
        assert!(errs("step = \"p1.2\"\nrenewals = 3\n")[0].contains("renewed 3"));
        assert!(parse("[[debt]]\nwho = \"me\"\n").is_err());
    }

    #[test]
    fn one_step_is_open_at_a_time() {
        let two = format!("{STEPS_OK}p1.3\t2026-12-01T02:00Z\t\n");
        assert!(errors("", &two, "2026-12-01")[0].contains("2 steps open"));
        assert!(errors("", STEPS_OK, "2026-12-01").is_empty());
    }

    #[test]
    fn today_is_a_date() {
        assert!(is_date(&today()), "{}", today());
    }
}
