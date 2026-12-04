//! The one escape from a ratchet, `tests/debt.toml`, and the migration's step log,
//! `plan/next/steps.tsv` (plan/next/design/guardrails.md G6; plan/next/migration.md).
//!
//! A debt row names what may stay worse, why, and until when: a date, or the exit of the
//! step it is tied to. A row past either fails, and a row is renewed at most twice. The step
//! log records when each step started and exited; two steps are open together only when neither depends on the other.
use std::collections::BTreeMap;
use std::path::Path;

pub const LEDGER: &str = "tests/debt.toml";
pub const STEPS: &str = "plan/next/steps.tsv";
const STEPS_HEADER: &str = "step\tstarted\texited";
const FIELDS: [&str; 7] = [
    "item", "items", "reason", "opened", "step", "expires", "renewals",
];
const MAX_RENEWALS: u32 = 2;
/// The ledger's length cap: debt is a short list of named exceptions, never a second allowlist.
const MAX_ROWS: usize = 20;
/// The most items one row may name: `items` groups the rows of one cause and one end, never a
/// way around [`MAX_ROWS`].
const MAX_ITEMS: usize = 20;
/// Hours a step of each `migration.md` size should take; a step past twice its size is eroding.
const SIZE_HOURS: [(&str, i64); 3] = [("S", 4), ("M", 12), ("L", 24)];
pub const MIGRATION: &str = "plan/next/migration.md";

/// One `[[debt]]` row: its fields and the line it starts on.
#[derive(Debug, Default)]
pub struct Debt {
    pub fields: BTreeMap<String, String>,
    pub line: usize,
}

/// What a row lets stay worse: its `item`, or each of its `items` (`a; b`).
pub fn items(d: &Debt) -> Vec<String> {
    let one = d.fields.get("item").map(|i| vec![i.clone()]);
    let many =
        (d.fields.get("items")).map(|v| v.split(';').map(|s| s.trim().to_string()).collect());
    one.or(many).unwrap_or_default()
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
pub fn errors(ledger: &str, steps_text: &str, migration: &str, today: &str) -> Vec<String> {
    let mut out = Vec::new();
    let steps = match steps(steps_text) {
        Ok(s) => s,
        Err(e) => return vec![e],
    };
    let open: Vec<&str> = (steps.iter())
        .filter(|(_, _, exited)| exited.is_empty())
        .map(|(s, _, _)| s.as_str())
        .collect();
    let needs = depends(migration);
    for (i, a) in open.iter().enumerate() {
        for b in &open[i + 1..] {
            if let Some((later, earlier)) = related(&needs, a, b) {
                out.push(format!(
                    "{STEPS}: {a} and {b} are open together, but {later} depends on {earlier}"
                ));
            }
        }
    }
    let exited = |step: &str| (steps.iter()).any(|(s, _, e)| s == step && !e.is_empty());
    let rows = match parse(ledger) {
        Ok(r) => r,
        Err(e) => return [out, vec![e]].concat(),
    };
    if rows.len() > MAX_ROWS {
        out.push(format!(
            "{LEDGER}: {} rows (at most {MAX_ROWS}); pay debt before adding more",
            rows.len()
        ));
    }
    for r in rows {
        let at = format!("{LEDGER}:{}", r.line);
        let get = |k: &str| r.fields.get(k).map(String::as_str);
        for k in ["reason", "opened"] {
            if get(k).is_none_or(str::is_empty) {
                out.push(format!("{at}: no `{k}`"));
            }
        }
        let named = items(&r);
        match (get("item"), get("items")) {
            (Some(_), Some(_)) => out.push(format!("{at}: both `item` and `items`")),
            (None, None) => out.push(format!("{at}: no `item`")),
            _ if named.iter().any(String::is_empty) => out.push(format!("{at}: an empty item")),
            _ if named.len() > MAX_ITEMS => out.push(format!(
                "{at}: {} items (at most {MAX_ITEMS}); pay debt before adding more",
                named.len()
            )),
            _ => {}
        }
        for e in named.iter().filter_map(|i| crate::bench::item(i)?.err()) {
            out.push(format!("{at}: {e}"));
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

/// Minutes since the epoch of a step-log stamp, `2026-12-01T09:16Z`.
fn minutes(stamp: &str) -> Option<i64> {
    let secs = crate::ciwall::epoch(&format!("{}:00Z", stamp.strip_suffix('Z')?))?;
    Some(secs / 60)
}

/// Step -> the steps its `Depends` cell names, from `migration.md`'s step table.
pub fn depends(migration: &str) -> BTreeMap<String, Vec<String>> {
    (migration.lines())
        .filter_map(|l| {
            let c: Vec<&str> = l
                .trim()
                .trim_matches('|')
                .split('|')
                .map(str::trim)
                .collect();
            let step = c.first()?.split_whitespace().next()?;
            let size = *c.get(3)?;
            (step.starts_with('p') && SIZE_HOURS.iter().any(|(s, _)| *s == size)).then(|| {
                let deps = (c[2].split([',', ' ']))
                    .map(|d| d.trim_end_matches('.'))
                    .filter(|d| d.starts_with('p'))
                    .map(str::to_string);
                (step.to_string(), deps.collect())
            })
        })
        .collect()
}

/// Whether `a` and `b` lie on one dependency chain: `(later, earlier)` when they do.
fn related<'s>(
    needs: &BTreeMap<String, Vec<String>>,
    a: &'s str,
    b: &'s str,
) -> Option<(&'s str, &'s str)> {
    let reaches = |from: &str, to: &str| {
        let mut stack = vec![from.to_string()];
        let mut seen = std::collections::BTreeSet::new();
        while let Some(s) = stack.pop() {
            for d in needs.get(&s).into_iter().flatten() {
                if d == to {
                    return true;
                }
                if seen.insert(d.clone()) {
                    stack.push(d.clone());
                }
            }
        }
        false
    };
    if reaches(a, b) {
        Some((a, b))
    } else if reaches(b, a) {
        Some((b, a))
    } else {
        None
    }
}

/// Step -> size letter, from `migration.md`'s step table (`| p1.2 cases | ... | L | ... |`).
pub fn sizes(migration: &str) -> BTreeMap<String, String> {
    (migration.lines())
        .filter_map(|l| {
            let c: Vec<&str> = l
                .trim()
                .trim_matches('|')
                .split('|')
                .map(str::trim)
                .collect();
            let step = c.first()?.split_whitespace().next()?;
            let size = *c.get(3)?;
            (step.starts_with('p') && SIZE_HOURS.iter().any(|(s, _)| *s == size))
                .then(|| (step.to_string(), size.to_string()))
        })
        .collect()
}

/// One line per logged step: its time so far against its size; `ERODING` past twice the size
/// (check step.open). `now` is a step-log stamp.
pub fn erosion(steps_text: &str, migration: &str, now: &str) -> Vec<(String, bool)> {
    let sizes = sizes(migration);
    let Ok(rows) = steps(steps_text) else {
        return Vec::new();
    };
    (rows.iter())
        .filter_map(|(step, started, exited)| {
            let end = if exited.is_empty() { now } else { exited };
            let took = minutes(end)? - minutes(started)?;
            let size = sizes.get(step)?;
            let budget = SIZE_HOURS.iter().find(|(s, _)| s == size)?.1 * 60;
            let eroding = took > 2 * budget;
            let state = if exited.is_empty() { "open" } else { "exited" };
            let flag = if eroding {
                "  ERODING: over 2x its size; split it or re-plan"
            } else {
                ""
            };
            let line = format!(
                "{step} ({size}, {state}): {}h{:02}m of {}h{flag}",
                took / 60,
                took % 60,
                budget / 60
            );
            Some((line, eroding))
        })
        .collect()
}

/// The ledger and steps log of the checkout, checked today.
pub fn check(root: &Path) -> Vec<String> {
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap_or_default();
    errors(&read(LEDGER), &read(STEPS), &read(MIGRATION), &today())
}

/// `cargo xtask step start|exit STEP`: opens a step (every step it depends on exited, no open step
/// on its dependency chain), or closes it
/// once `xtask exit STEP` passes.
pub fn step_main(root: &Path, args: &[String]) -> bool {
    let (Some(verb), Some(step)) = (args.first(), args.get(1)) else {
        if args.first().map(String::as_str) == Some("report") {
            let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap_or_default();
            let now = crate::output(root, "date", &["-u", "+%Y-%m-%dT%H:%MZ"]).unwrap_or_default();
            for (line, _) in erosion(&read(STEPS), &read(MIGRATION), now.trim()) {
                println!("{line}");
            }
            return true;
        }
        eprintln!("usage: cargo xtask step start|exit STEP | report");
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
            let needs = depends(&std::fs::read_to_string(root.join(MIGRATION)).unwrap_or_default());
            let exited = |d: &str| rows.iter().any(|(s, _, e)| s == d && !e.is_empty());
            if let Some(d) = needs
                .get(step.as_str())
                .into_iter()
                .flatten()
                .find(|d| !exited(d))
            {
                eprintln!("step: {step} depends on {d}, which has not exited");
                return false;
            }
            let open = rows.iter().filter(|(_, _, e)| e.is_empty());
            if let Some((o, _, _)) = open
                .into_iter()
                .find(|(o, _, _)| related(&needs, o, step).is_some())
            {
                eprintln!("step: {o} is open on {step}'s dependency chain; exit it first");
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
    crate::artifact::write(&path, text).is_ok()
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
        let errs = |extra: &str| errors(&row(extra), STEPS_OK, "", "2026-12-05");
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
        let bench = |item: &str| row("expires = \"2026-12-09\"\n").replace("\"x\"", item);
        let ok = bench("\"bench: check-cold.bag under 900 ms\"");
        assert_eq!(
            errors(&ok, STEPS_OK, "", "2026-12-05"),
            Vec::<String>::new()
        );
        let bad = bench("\"bench: check-cold.bag 900\"");
        assert!(errors(&bad, STEPS_OK, "", "2026-12-05")[0].contains("bench: NAME under N ms"));
    }

    #[test]
    fn one_row_names_at_most_twenty_items_of_one_cause() {
        let row = |n: usize| {
            let items: Vec<String> = (0..n)
                .map(|i| format!("status: c{i}.cp check next"))
                .collect();
            format!("[[debt]]\nitems = \"{}\"\nreason = \"r\"\nopened = \"2026-12-01\"\nexpires = \"2026-12-09\"\n", items.join("; "))
        };
        assert!(errors(&row(20), STEPS_OK, "", "2026-12-01").is_empty());
        assert!(errors(&row(21), STEPS_OK, "", "2026-12-01")[0].contains("21 items"));
        assert_eq!(items(&parse(&row(2)).unwrap()[0]).len(), 2);
        let both = row(1).replace("items = ", "item = \"x\"\nitems = ");
        assert!(errors(&both, STEPS_OK, "", "2026-12-01")[0].contains("both"));
    }

    #[test]
    fn a_step_past_twice_its_size_erodes() {
        let plan = "| Step | Change | Depends | Size | Exit |\n| p1.1 baseline | x | - | S | y |\n| p1.2 cases | x | p1.1 | L | y |\n";
        let e = erosion(STEPS_OK, plan, "2026-12-03T02:00Z");
        assert_eq!(e[0], ("p1.1 (S, exited): 1h00m of 4h".to_string(), false));
        assert!(e[1].1 && e[1].0.starts_with("p1.2 (L, open): 49h00m"));
        let many: String = (0..21).map(|_| "[[debt]]\nitem = \"x\"\nreason = \"y\"\nopened = \"2026-12-01\"\nexpires = \"2027-01-01\"\n").collect();
        assert!(errors(&many, STEPS_OK, "", "2026-12-05")[0].contains("21 rows"));
    }

    #[test]
    fn steps_on_one_chain_are_not_open_together() {
        let table = "| p1.2 a | x | p1.1 | S | e |\n| p1.3 b | x | p1.2 | S | e |\n| p1.4 c | x | p1.1 | S | e |\n";
        let chain = format!("{STEPS_OK}p1.3\t2026-12-01T02:00Z\t\n");
        assert!(errors("", &chain, table, "2026-12-01")[0].contains("p1.3 depends on p1.2"));
        let lanes = format!("{STEPS_OK}p1.4\t2026-12-01T02:00Z\t\n");
        assert!(errors("", &lanes, table, "2026-12-01").is_empty());
        assert!(errors("", STEPS_OK, table, "2026-12-01").is_empty());
    }

    #[test]
    fn today_is_a_date() {
        assert!(is_date(&today()), "{}", today());
    }
}
