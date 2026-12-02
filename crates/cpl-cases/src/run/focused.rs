//! The focused corpus (check bench.focused-front): the cases a quick front-end run pins, and
//! the wall-time budget it must meet.

use super::{all_cases, cache};
use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

/// The focused corpus's ids, one a line; `#` lines are comments.
pub const FOCUSED: &str = "tests/focused.txt";

/// The ids [`FOCUSED`] pins, or which of them no case has.
pub fn focused(root: &Path) -> Result<BTreeSet<String>, String> {
    let text =
        std::fs::read_to_string(root.join(FOCUSED)).map_err(|e| format!("{FOCUSED}: {e}"))?;
    let ids = pinned_ids(&text);
    let have: BTreeSet<String> = all_cases(root).into_iter().map(|(id, _)| id).collect();
    let gone: Vec<&str> = ids
        .iter()
        .filter(|i| !have.contains(*i))
        .map(String::as_str)
        .collect();
    match gone.is_empty() {
        true => Ok(ids),
        false => Err(format!(
            "{FOCUSED} pins ids no case has (replace each with a case of its directory): {}",
            gone.join(" ")
        )),
    }
}

fn pinned_ids(text: &str) -> BTreeSet<String> {
    (text.lines().map(str::trim))
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(String::from)
        .collect()
}

/// Budget of check bench.focused-front, per case on a full machine, in ms: run, and kept. A
/// focused front-end run of 300 cases takes at most 60 s, its rerun with nothing changed 10 s.
const FOCUSED_MS: (u64, u64) = (200, 33);

/// A front-end run's wall time against [`FOCUSED_MS`] for the cases it ran and kept, and
/// whether it went over.
pub(super) fn focused_line(cases: usize, wall: Duration) -> (String, bool) {
    let kept = cache::HITS.load(std::sync::atomic::Ordering::Relaxed) as u64;
    let ran = (cases as u64).saturating_sub(kept);
    let budget = Duration::from_millis(ran * FOCUSED_MS.0 + kept * FOCUSED_MS.1);
    let verdict = if wall > budget { "over" } else { "within" };
    let line = format!("budget bench.focused-front: {cases} cases, {kept} kept, in {wall:.1?}: {verdict} {budget:.1?}");
    (line, wall > budget)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_focused_corpus_pins_only_cases_that_exist() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let ids = focused(&root).unwrap_or_else(|e| panic!("{e}"));
        assert!((250..=350).contains(&ids.len()), "{} ids", ids.len());
    }

    #[test]
    fn comments_and_blank_lines_pin_nothing() {
        let ids = pinned_ids("# why\n\ncore-01/a.cp\n  next/b.cp \n");
        assert_eq!(
            ids,
            BTreeSet::from(["core-01/a.cp".into(), "next/b.cp".into()])
        );
    }
}
