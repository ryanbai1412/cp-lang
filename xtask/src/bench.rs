//! Bench measures against their budgets. A measure over its budget fails its check unless a
//! `tests/debt.toml` row names it as `bench: NAME under N ms`: then it may stay over while under
//! that ceiling, so a nightly run goes red only on a new regression or an expired row.
use std::collections::BTreeMap;
use std::path::Path;

/// One timed measure of a bench check: `ms` against its `budget`, both in ms.
pub struct Measure {
    pub name: String,
    pub ms: u64,
    pub budget: u64,
}

/// The measures a debt row may name: bench.corpus-front's, then bench.check-cold's per reference.
pub fn names() -> Vec<String> {
    let front = ["corpus-front.p95", "corpus-front.max"].map(String::from);
    let cold = crate::work::REFERENCES.map(|(r, _)| format!("check-cold.{r}"));
    front.into_iter().chain(cold).collect()
}

/// A debt item's measure and ceiling, `None` for an item of another kind, an error for a
/// `bench:` item that is malformed or names no measure.
pub fn item(i: &str) -> Option<Result<(String, u64), String>> {
    let rest = i.strip_prefix("bench:")?;
    let words: Vec<&str> = rest.split_whitespace().collect();
    Some(match words[..] {
        [name, "under", n, "ms"] if names().iter().any(|m| m == name) => n
            .parse()
            .map(|n| (name.to_string(), n))
            .map_err(|_| format!("`{i}`: `{n}` is no count of ms")),
        [name, "under", _, "ms"] => Err(format!(
            "`{i}`: no measure `{name}` (one of {})",
            names().join(", ")
        )),
        _ => Err(format!("`{i}` is not `bench: NAME under N ms`")),
    })
}

/// The ceilings `tests/debt.toml` lets each owed measure stay under.
pub fn owed(root: &Path) -> BTreeMap<String, u64> {
    let text = std::fs::read_to_string(root.join(crate::debt::LEDGER)).unwrap_or_default();
    (crate::debt::parse(&text).unwrap_or_default().iter())
        .flat_map(crate::debt::items)
        .filter_map(|i| item(&i)?.ok())
        .collect()
}

/// `(failures, notes)`: a measure over its budget fails unless owed and under its ceiling; an
/// owed one back within budget asks for its row to go.
pub fn judge(measures: &[Measure], owed: &BTreeMap<String, u64>) -> (Vec<String>, Vec<String>) {
    let (mut fail, mut note) = (Vec::new(), Vec::new());
    for Measure { name, ms, budget } in measures {
        let over = format!("{name}: {ms} ms, over its {budget} ms budget");
        match owed.get(name) {
            _ if ms < budget => {
                if owed.contains_key(name) {
                    note.push(format!(
                        "{name}: {ms} ms is within its {budget} ms budget; drop its tests/debt.toml item"
                    ));
                }
            }
            Some(c) if ms < c => {
                note.push(format!("{over}, under the {c} ms tests/debt.toml owes"))
            }
            Some(c) => fail.push(format!(
                "{over} and the {c} ms tests/debt.toml owes: a regression"
            )),
            None => fail.push(format!(
                "{over}; fix it, or owe it with a tests/debt.toml item `bench: {name} under N ms`"
            )),
        }
    }
    (fail, note)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(name: &str, ms: u64) -> Measure {
        let budget = 100;
        Measure {
            name: name.to_string(),
            ms,
            budget,
        }
    }

    #[test]
    fn a_bench_item_names_a_measure_and_its_ceiling() {
        let max = "bench: corpus-front.max under 1100 ms";
        assert_eq!(item(max), Some(Ok(("corpus-front.max".to_string(), 1100))));
        assert_eq!(item("status: a.cp check next"), None);
        assert!(item("bench: corpus-front.max 1100").unwrap().is_err());
        assert!(item("bench: corpus-front.min under 9 ms")
            .unwrap()
            .unwrap_err()
            .contains("no measure"));
        assert!(item("bench: check-cold.bag under x ms").unwrap().is_err());
    }

    #[test]
    fn over_budget_fails_unless_owed_and_under_the_ceiling() {
        let owed = BTreeMap::from([("check-cold.bag".to_string(), 200)]);
        let (fail, note) = judge(
            &[m("check-cold.bag", 150), m("corpus-front.max", 90)],
            &owed,
        );
        assert!(fail.is_empty(), "{fail:?}");
        assert!(note[0].contains("under the 200 ms"), "{note:?}");
        let (fail, _) = judge(&[m("check-cold.bag", 200)], &owed);
        assert!(fail[0].contains("a regression"), "{fail:?}");
        let (fail, _) = judge(&[m("corpus-front.max", 100)], &owed);
        assert!(fail[0].contains("owe it with"), "{fail:?}");
        let (fail, note) = judge(&[m("check-cold.bag", 99)], &owed);
        assert!(fail.is_empty() && note[0].contains("drop its"), "{note:?}");
    }
}
