//! `cpl-cases coverage COV.json`: the compiler code the last instrumented case run reached
//! (signals.md 7b), from `cargo llvm-cov report --json`, as JSON lines: the run's `cpl-id/1`
//! (and `cpl-stale/1` when another build made it), a `cpl-cov/1` per crate, least reached first,
//! up to `rows` `cpl-unreached/1` (a fn no case reached, by `file:line`), then `cpl-end/1`.
//! `cargo xtask coverage` makes the run and the report.
use crate::triage::quote;
use cpl_json::Value;
use std::collections::BTreeMap;

/// Each fn under `crates/` that `cov` covers, by its file (relative to `root`) and first
/// line, with whether any of its instances ran.
pub fn fns(cov: &Value, root: &str) -> BTreeMap<(String, u64), bool> {
    let mut out = BTreeMap::new();
    let data = first(cov.get("data"));
    for f in data
        .and_then(|d| d.get("functions")?.as_array())
        .unwrap_or_default()
    {
        let file = first(f.get("filenames")).and_then(Value::as_str);
        let line = first(first(f.get("regions"))).and_then(Value::as_u64);
        let (Some(file), Some(line)) = (file, line) else {
            continue;
        };
        let Some(rel) = file.strip_prefix(root).map(|p| p.trim_start_matches('/')) else {
            continue;
        };
        if rel.starts_with("crates/") {
            let ran = f.get("count").and_then(Value::as_u64).unwrap_or(0) > 0;
            *out.entry((rel.to_string(), line)).or_insert(false) |= ran;
        }
    }
    out
}

fn first(v: Option<&Value>) -> Option<&Value> {
    v.and_then(Value::as_array).and_then(|a| a.first())
}

/// The name a source line declares: the word after `fn `, else `closure`.
pub fn name_at(line: &str) -> String {
    let Some((_, rest)) = line.split_once("fn ") else {
        return "closure".to_string();
    };
    let name: String = (rest.chars())
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    if name.is_empty() {
        "closure".to_string()
    } else {
        name
    }
}

/// What one coverage report reads: the run's `id.txt` line, the checkout's build, and
/// the source line a `file:line` names.
pub struct Run<'a> {
    pub id: &'a str,
    pub now: &'a str,
    pub line: &'a dyn Fn(&str, u64) -> String,
}

/// The report on `fns`, unreached fns only from `krate` when given, at most `rows` of them.
pub fn report(
    fns: &BTreeMap<(String, u64), bool>,
    run: &Run,
    krate: Option<&str>,
    rows: usize,
) -> Vec<String> {
    let crate_of = |file: &str| file.split('/').nth(1).unwrap_or("?").to_string();
    let mut out = vec![run.id.trim().to_string()];
    out.extend(crate::ident::stale(run.id, run.now, "cargo xtask coverage"));
    let mut by: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for ((file, _), &ran) in fns {
        let e = by.entry(crate_of(file)).or_default();
        e.0 += 1;
        e.1 += usize::from(ran);
    }
    let share = |&(n, r): &(usize, usize)| r as f64 / n.max(1) as f64;
    let mut crates: Vec<_> = by.iter().collect();
    crates.sort_by(|a, b| share(a.1).total_cmp(&share(b.1)).then(a.0.cmp(b.0)));
    for (name, n) in &crates {
        out.push(format!(
            "{{\"schema\":\"cpl-cov/1\",\"crate\":{},\"fns\":{},\"reached\":{},\"share\":{:.2}}}",
            quote(name),
            n.0,
            n.1,
            share(n)
        ));
    }
    let unreached: Vec<_> = (fns.iter())
        .filter(|((file, _), &ran)| !ran && krate.is_none_or(|k| crate_of(file) == k))
        .map(|((file, line), _)| (file, *line))
        .collect();
    for &(file, line) in unreached.iter().take(rows) {
        out.push(format!(
            "{{\"schema\":\"cpl-unreached/1\",\"at\":{},\"fn\":{}}}",
            quote(&format!("{file}:{line}")),
            quote(&name_at(&(run.line)(file, line)))
        ));
    }
    let next = match krate {
        None => "cargo xtask coverage --crate NAME: that crate's unreached fns",
        Some(_) => "a case that reaches an unreached fn, or delete the fn",
    };
    out.push(format!(
        "{{\"schema\":\"cpl-end/1\",\"records\":{},\"unreached\":{},\"dropped\":{},\"next\":{}}}",
        out.len() - 1,
        unreached.len(),
        unreached.len().saturating_sub(rows),
        quote(next)
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// check signals.code-coverage: of two instances of one fn, either running reaches it; a
    /// fn outside `crates/` is left out; the least reached crate comes first and an unreached
    /// fn is named from its source line.
    #[test]
    fn a_planted_unreached_fn_is_named_and_its_crate_ranks_first() {
        let cov = cpl_json::parse(
            r#"{"data":[{"functions":[
            {"count":0,"filenames":["/r/crates/a/src/x.rs"],"regions":[[3,1,4,2,0,0,0,0]]},
            {"count":5,"filenames":["/r/crates/a/src/x.rs"],"regions":[[3,1,4,2,5,0,0,0]]},
            {"count":0,"filenames":["/r/crates/b/src/y.rs"],"regions":[[9,1,9,2,0,0,0,0]]},
            {"count":1,"filenames":["/r/crates/b/src/y.rs"],"regions":[[20,1,21,2,1,0,0,0]]},
            {"count":0,"filenames":["/rustlib/std.rs"],"regions":[[1,1,1,2,0,0,0,0]]}]}]}"#,
        )
        .unwrap();
        let fns = fns(&cov, "/r");
        assert_eq!(fns.len(), 3, "{fns:?}");
        let id = "{\"schema\":\"cpl-id/1\",\"build\":\"b1\"}";
        let line = |f: &str, l: u64| format!("{f}:{l}: pub(crate) fn go_on<T>(x: T)");
        let run = Run {
            id,
            now: "b1",
            line: &line,
        };
        let out = report(&fns, &run, None, 10);
        assert!(
            out[1].contains("\"crate\":\"b\"") && out[1].contains("0.50"),
            "{out:#?}"
        );
        assert!(out[2].contains("\"crate\":\"a\"") && out[2].contains("1.00"));
        assert_eq!(
            out[3],
            "{\"schema\":\"cpl-unreached/1\",\"at\":\"crates/b/src/y.rs:9\",\"fn\":\"go_on\"}"
        );
        assert!(out[4].contains("\"unreached\":1"), "{}", out[4]);
        assert_eq!(report(&fns, &run, Some("a"), 10).len(), 4);
    }

    #[test]
    fn a_line_without_fn_is_a_closure() {
        assert_eq!(name_at("    let f = |x| x + 1;"), "closure");
        assert_eq!(name_at("fn main() {"), "main");
    }
}
