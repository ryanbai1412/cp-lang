//! `cpl-cases diags`: how good the errors a contestant sees are (signals.md 7c), as JSON lines.
//! A passing error case's check row pins the diagnostic it got (`CODE: message = help: ...`),
//! so a changed message is a changed row in `tests/status.tsv`, shown in the run and the diff.
//! The report reads those rows: per registered code, how many cases pin it, their median message
//! length and how many carry a help line, codes no case pins first; then `cpl-end/1`.
use crate::status::Rows;
use crate::triage::quote;
use std::collections::BTreeMap;

/// The note a passing error case's check row pins: the diagnostic's code, message and help.
pub fn pinned(code: &str, message: &str, help: Option<&str>) -> String {
    match help {
        Some(h) => format!("{code}: {message} = help: {h}"),
        None => format!("{code}: {message}"),
    }
}

/// The report over `rows` (`tests/status.tsv`) for the registered `codes`, at most `limit`
/// code records.
pub fn report(rows: &Rows, codes: &[&str], limit: usize) -> Vec<String> {
    let mut by: BTreeMap<&str, Vec<&str>> = codes.iter().map(|c| (*c, Vec::new())).collect();
    for (k, r) in rows {
        let pins = k.stage == "check" && r.verdict == "pass";
        let Some((code, _)) = r.note.split_once(": ").filter(|_| pins) else {
            continue;
        };
        by.entry(code).or_default().push(&r.note);
    }
    let mut ranked: Vec<(&str, Vec<&str>)> = by.into_iter().collect();
    ranked.sort_by_key(|(c, notes)| (notes.len(), *c));
    let mut out = Vec::new();
    for (code, notes) in ranked.iter().take(limit) {
        let mut lens: Vec<usize> = notes.iter().map(|n| message(n).chars().count()).collect();
        lens.sort();
        let median = lens.get(lens.len() / 2).copied().unwrap_or(0);
        let helped = notes.iter().filter(|n| n.contains(" = help: ")).count();
        out.push(format!(
            "{{\"schema\":\"cpl-diag-code/1\",\"code\":{},\"cases\":{},\"median_len\":{median},\"with_help\":{helped}}}",
            quote(code),
            notes.len()
        ));
    }
    let bare = ranked.iter().filter(|(_, n)| n.is_empty()).count();
    let pinned: usize = ranked.iter().map(|(_, n)| n.len()).sum();
    out.push(format!(
        "{{\"schema\":\"cpl-end/1\",\"records\":{},\"dropped\":{},\"codes\":{},\"unpinned_codes\":{bare},\"pinned_cases\":{pinned},\"next\":{}}}",
        out.len(),
        ranked.len().saturating_sub(limit),
        ranked.len(),
        quote("cargo xtask explain CODE: what a code means; grep tests/status.tsv for its cases")
    ));
    out
}

/// A pinned note's message: past its code, before its help.
fn message(note: &str) -> &str {
    let rest = note.split_once(": ").map_or(note, |(_, m)| m);
    rest.split(" = help: ").next().unwrap_or(rest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::{Key, Row};

    /// check signals.diag-quality: a code no case pins comes first with 0 cases, and a pinned code
    /// counts its cases, message length and help lines.
    #[test]
    fn a_code_no_case_pins_comes_first() {
        let mut rows = Rows::new();
        let pin = |m: &str, h| Row::new("pass", &pinned("E0806", m, h));
        rows.insert(
            Key::new("a.cp", "check", "next"),
            pin("say the type", Some("as in `x: Int`")),
        );
        rows.insert(Key::new("b.cp", "check", "next"), pin("no type", None));
        rows.insert(Key::new("c.cp", "check", "next"), Row::new("pass", ""));
        rows.insert(
            Key::new("d.cp", "run", "interp"),
            Row::new("pass", "E0806: not a pin"),
        );
        let out = report(&rows, &["E0806", "E0001"], 10);
        assert!(
            out[0].contains("\"code\":\"E0001\",\"cases\":0"),
            "{out:#?}"
        );
        assert!(
            out[1].contains("\"cases\":2,\"median_len\":12,\"with_help\":1"),
            "{out:#?}"
        );
        assert!(
            out[2].contains("\"unpinned_codes\":1,\"pinned_cases\":2"),
            "{}",
            out[2]
        );
    }
}
