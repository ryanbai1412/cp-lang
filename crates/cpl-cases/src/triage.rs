//! Triage: each failing row's cause, from a registry anyone extends (signals.md 6). A cause is
//! a pure test over one row and a one-line pointer to its fix, with fixture rows it must claim
//! and rows it must leave, which the tests below hold it to. The first cause that claims a row
//! is its cause; `cpl-cases diff` groups rows by cause, largest group first, and rows no cause
//! claims by verdict and code, as `unclassified`.
use crate::status::{Key, Row};
use std::collections::BTreeMap;

/// One row as a cause reads it.
pub struct Seen<'a> {
    pub stage: &'a str,
    pub verdict: &'a str,
    pub note: &'a str,
    /// The compiler line behind the row's first diagnostic (`crates/..:LINE`), or empty: a
    /// cause can claim every row one checker function made.
    pub origin: &'a str,
}

/// A run's `CASE<TAB>STAGE<TAB>CONFIG<TAB>ORIGIN` lines, beside its status.tsv.
pub const ORIGINS: &str = "origins.tsv";

/// [`ORIGINS`]'s text as a map from row to origin.
pub fn origins(text: &str) -> BTreeMap<Key, String> {
    (text.lines())
        .filter_map(|l| {
            let mut f = l.splitn(4, '\t');
            let (case, stage, config) = (f.next()?, f.next()?, f.next()?);
            Some((Key::new(case, stage, config), f.next()?.to_string()))
        })
        .collect()
}

impl<'a> Seen<'a> {
    /// The diagnostic code the row got: the last one its note names (`wanted E0302 on line 4,
    /// got: ... E0203: ...` got E0203).
    pub fn code(&self) -> Option<&'a str> {
        let n = self.note;
        (n.match_indices('E'))
            .filter(|(i, _)| !n[..*i].ends_with(|c: char| c.is_alphanumeric()))
            .filter_map(|(i, _)| n.get(i..i + 5))
            .rfind(|c| c[1..].bytes().all(|b| b.is_ascii_digit()))
    }
    fn coded(&self, prefix: &str) -> bool {
        self.code().is_some_and(|c| c.starts_with(prefix))
    }
}

/// A fixture row: stage, verdict, note.
type Fixture = (&'static str, &'static str, &'static str);

pub struct Cause {
    /// Stable id, `area.what`.
    pub id: &'static str,
    /// The first thing to run or read to fix a row with this cause.
    pub fix: &'static str,
    pub claims: fn(&Seen) -> bool,
    /// Rows this cause must be the cause of, and rows it must not claim.
    pub claimed: &'static [Fixture],
    pub left: &'static [Fixture],
}

/// Every cause, in the order they are asked. Add one with its fixtures; keep the more
/// specific ahead of the more general.
pub const CAUSES: &[Cause] = &[
    Cause {
        id: "internal.ir-broken",
        fix: "a stage broke an IR rule: `cargo xtask dump FILE --item F --diff` shows which stage made it",
        claims: |s| s.coded("E9999") && s.note.contains(" IR: "),
        claimed: &[("check", "wrong-reject", "link: E9999: Instances IR: Seq.count: a break or continue outside a loop [stray-break]")],
        left: &[("check", "wrong-reject", "link: E9999: no impl provides `sum` for this type")],
    },
    Cause {
        id: "link.no-impl",
        fix: "link found no impl for a call the checker accepted: `--log 'impls=trace@*'` shows each candidate and why it lost",
        claims: |s| s.coded("E9999") && s.note.contains("no impl provides"),
        claimed: &[("check", "wrong-error", "wanted E0203 on line 5, got: link: E9999: no impl provides `sum` for this type")],
        left: &[("check", "wrong-reject", "check: program:4:7: E0606: `List<Int>` does not implement `Mul`")],
    },
    Cause {
        id: "unbuilt.slice",
        fix: "a form the new pipeline does not build yet: the run's queue.txt lists them by cause",
        claims: |s| s.verdict == "unbuilt",
        claimed: &[("check", "unbuilt", "link: slice: `Domain.count` uses a type argument as a domain")],
        left: &[("check", "wrong-reject", "check: program:3:10: E0302: expected `Int`, found `Bool`")],
    },
    Cause {
        id: "run.timeout",
        fix: "rerun the case alone: slow alone means profile it, fast alone means the machine was loaded",
        claims: |s| s.verdict == "timeout",
        claimed: &[("check", "timeout", "the interpreter passed 10 s")],
        left: &[("run", "wrong-output", "line 1: wanted 3, got 4")],
    },
    Cause {
        id: "check.wrong-code",
        fix: "the case wants another diagnostic: `--log diag` names the compiler line that chose this one",
        claims: |s| s.verdict == "wrong-error",
        claimed: &[("check", "wrong-error", "wanted E0302 on line 10, got: check: program:10:12: E0203: `inv` is a method: call it with `()`")],
        left: &[("check", "wrong-reject", "check: program:5:13: E0201: no `argmax` in scope")],
    },
    Cause {
        id: "check.no-impl",
        fix: "the checker found no impl: `--log 'impls=trace@*TRAIT*'` shows each candidate and why it lost",
        claims: |s| s.verdict == "wrong-reject" && s.coded("E0606"),
        claimed: &[("check", "wrong-reject", "check: program:5:7: E0606: `?Int` does not implement `Add`")],
        left: &[("check", "wrong-reject", "check: program:6:1: E0603: `x` escapes its lend")],
    },
    Cause {
        id: "own.wrong-reject",
        fix: "an ownership error on a valid program: `--log own@ITEM`; p17-plan.md lists the known checker gaps",
        claims: |s| s.verdict == "wrong-reject" && s.coded("E06"),
        claimed: &[("check", "wrong-reject", "check: program:6:1: E0603: `x` escapes its lend")],
        left: &[("check", "wrong-reject", "check: program:3:10: E0302: expected `Int`, found `Bool`")],
    },
    Cause {
        id: "check.type-mismatch",
        fix: "two types failed to unify: `--log unify=trace@ITEM` shows the pair (`ok` false)",
        claims: |s| s.verdict == "wrong-reject" && s.coded("E0302"),
        claimed: &[("check", "wrong-reject", "check: program:3:10: E0302: expected `Int`, found `Bool`")],
        left: &[("check", "wrong-reject", "check: program:10:10: E0203: `Log` has no member `v`")],
    },
    Cause {
        id: "check.no-member",
        fix: "a member or method was not found: `cargo xtask query FILE decls` shows the type's members; `--log 'impls=trace@*'` the impls searched for a method",
        claims: |s| s.verdict == "wrong-reject" && s.coded("E0203"),
        claimed: &[("check", "wrong-reject", "check: program:10:10: E0203: `Log` has no member `v`")],
        left: &[("check", "wrong-reject", "check: program:5:13: E0201: no `argmax` in scope")],
    },
    Cause {
        id: "run.wrong-result",
        fix: "the program ran to the wrong output or trap: `cargo xtask dump FILE --item F --diff` shows each stage's IR; compare `--engine` with the interpreter",
        claims: |s| s.stage == "run" && matches!(s.verdict, "wrong-output" | "wrong-trap"),
        claimed: &[("run", "wrong-trap", "wanted no trap, got: index 5 out of 0..5")],
        left: &[("check", "wrong-output", "line 1: wanted 3, got 4")],
    },
];

/// The cause of a row: the first that claims it.
pub fn cause_of(s: &Seen) -> Option<&'static Cause> {
    CAUSES.iter().find(|c| (c.claims)(s))
}

/// One changed row: what it was before, if anything, and what it is now.
pub struct Changed<'a> {
    pub key: &'a Key,
    pub was: Option<&'a Row>,
    pub now: &'a Row,
    pub origin: &'a str,
}

/// Rows sharing a cause, or with none, a verdict and code.
pub struct Group<'a> {
    pub cause: Option<&'static Cause>,
    pub verdict: &'a str,
    pub code: Option<&'a str>,
    pub rows: Vec<Changed<'a>>,
}

/// `rows` grouped by cause, the largest group first, then by name.
pub fn groups<'a>(rows: impl IntoIterator<Item = Changed<'a>>) -> Vec<Group<'a>> {
    let mut by: BTreeMap<String, Group<'a>> = BTreeMap::new();
    for r in rows {
        let (stage, verdict, note) = (r.key.stage.as_str(), r.now.verdict.as_str(), &r.now.note);
        let s = Seen {
            stage,
            verdict,
            note,
            origin: r.origin,
        };
        let cause = cause_of(&s);
        let code = s.code();
        let name = match cause {
            Some(c) => c.id.to_string(),
            None => format!("~{verdict} {}", code.unwrap_or("-")),
        };
        let code = cause.is_none().then_some(code).flatten();
        (by.entry(name).or_insert_with(|| Group {
            cause,
            verdict,
            code,
            rows: Vec::new(),
        }))
        .rows
        .push(r);
    }
    let mut out: Vec<(String, Group)> = by.into_iter().collect();
    out.sort_by(|(a, x), (b, y)| y.rows.len().cmp(&x.rows.len()).then(a.cmp(b)));
    out.into_iter().map(|(_, g)| g).collect()
}

/// The groups as `cpl-triage/1` JSON lines, at most `limit` of them, each with up to 3 sample
/// rows (`sample_dropped` the rest) and, when `changes`, how many rows went from each verdict to each; then `cpl-end/1`.
pub fn render(groups: &[Group], limit: usize, changes: bool) -> String {
    let (mut out, show) = (String::new(), changes);
    for g in groups.iter().take(limit) {
        let mut changes: BTreeMap<String, usize> = BTreeMap::new();
        for r in &g.rows {
            let was = r.was.map_or("no row", |w| w.verdict.as_str());
            *changes
                .entry(format!("{was} -> {}", r.now.verdict))
                .or_default() += 1;
        }
        let changes: Vec<String> = (changes.iter().filter(|_| show))
            .map(|(c, n)| format!("{}:{n}", quote(c)))
            .collect();
        let sample: Vec<String> = (g.rows.iter().take(3))
            .map(|r| {
                let k = r.key;
                format!(
                    "{{\"case\":{},\"stage\":{},\"config\":{},\"note\":{},\"origin\":{}}}",
                    quote(&k.case),
                    quote(&k.stage),
                    quote(&k.config),
                    quote(&r.now.note),
                    quote(r.origin)
                )
            })
            .collect();
        let (cause, fix) = match g.cause {
            Some(c) => (quote(c.id), quote(c.fix)),
            None => ("null".into(), "null".into()),
        };
        let code = g.code.map_or("null".into(), quote);
        out += &format!(
            "{{\"schema\":\"cpl-triage/1\",\"cause\":{cause},\"fix\":{fix},\"verdict\":{},\"code\":{code},\"rows\":{},\"changes\":{{{}}},\"sample\":[{}],\"sample_dropped\":{}}}\n",
            quote(g.verdict),
            g.rows.len(),
            changes.join(","),
            sample.join(","),
            g.rows.len() - sample.len()
        );
    }
    let rows: usize = groups.iter().map(|g| g.rows.len()).sum();
    let classified: usize = (groups.iter().filter(|g| g.cause.is_some()))
        .map(|g| g.rows.len())
        .sum();
    let dropped = groups.len().saturating_sub(limit);
    let next = match (dropped, rows > classified) {
        (0, false) => String::new(),
        (0, true) => {
            "a row no cause claims: add a cause with its fixtures to crates/cpl-cases/src/triage.rs"
                .into()
        }
        _ => format!(
            "{dropped} smaller groups left out: pass --limit {}",
            groups.len()
        ),
    };
    out += &format!(
        "{{\"schema\":\"cpl-end/1\",\"groups\":{},\"rows\":{rows},\"classified\":{classified},\"dropped\":{dropped},\"limit\":{limit},\"next\":{}}}\n",
        groups.len(),
        quote(&next)
    );
    out
}

/// Every cause as a `cpl-cause/1` JSON line, in the order they are asked.
pub fn listed() -> String {
    (CAUSES.iter())
        .map(|c| {
            let n = c.claimed.len() + c.left.len();
            format!(
                "{{\"schema\":\"cpl-cause/1\",\"id\":{},\"fix\":{},\"fixtures\":{n}}}\n",
                quote(c.id),
                quote(c.fix)
            )
        })
        .collect()
}

pub(crate) fn quote(s: &str) -> String {
    let mut q = String::from('"');
    for c in s.chars() {
        match c {
            '"' => q += "\\\"",
            '\\' => q += "\\\\",
            c if (c as u32) < 0x20 => q += &format!("\\u{:04x}", c as u32),
            c => q.push(c),
        }
    }
    q + "\""
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(f: &Fixture) -> Seen<'static> {
        Seen {
            stage: f.0,
            verdict: f.1,
            note: f.2,
            origin: "",
        }
    }

    #[test]
    fn every_cause_claims_its_fixtures_and_leaves_the_others() {
        for c in CAUSES {
            assert!(
                !c.claimed.is_empty() && !c.left.is_empty(),
                "{}: needs fixtures both ways",
                c.id
            );
            for f in c.claimed {
                assert_eq!(cause_of(&seen(f)).map(|c| c.id), Some(c.id), "{f:?}");
            }
            for f in c.left {
                assert!(!(c.claims)(&seen(f)), "{}: claims {f:?}", c.id);
            }
        }
        let mut ids: Vec<&str> = CAUSES.iter().map(|c| c.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), CAUSES.len(), "cause ids are unique");
    }

    #[test]
    fn a_code_is_the_last_one_the_note_names() {
        let s = seen(&(
            "check",
            "wrong-error",
            "wanted E0302 on line 4, got: x: E0203: no",
        ));
        assert_eq!(s.code(), Some("E0203"));
        assert_eq!(seen(&("check", "timeout", "TIMEOUT E12")).code(), None);
    }

    #[test]
    fn unclaimed_rows_group_by_verdict_and_code_largest_first() {
        let k = |c: &str| Key::new(c, "check", "next");
        let (a, b, c) = (k("a"), k("b"), k("c"));
        let rejected = Row::new("wrong-reject", "check: program:1:1: E0201: no `x` in scope");
        let slow = Row::new("timeout", "the interpreter passed 10 s");
        let rows = [(&a, &rejected), (&b, &rejected), (&c, &slow)];
        let g = groups(rows.map(|(key, now)| Changed {
            key,
            was: None,
            now,
            origin: "",
        }));
        assert_eq!(g.len(), 2);
        assert_eq!(
            (g[0].cause.map(|c| c.id), g[0].code, g[0].rows.len()),
            (None, Some("E0201"), 2)
        );
        assert_eq!(g[1].cause.map(|c| c.id), Some("run.timeout"));
    }

    #[test]
    fn a_runs_origin_reaches_its_row_and_the_sample() {
        let text = "a.cp\tcheck\tnext\tcrates/cpl-next-check/src/call.rs:129\nbroken line\n";
        let origins = origins(text);
        let k = Key::new("a.cp", "check", "next");
        assert_eq!(origins.len(), 1);
        let origin = origins.get(&k).map_or("", String::as_str);
        assert_eq!(origin, "crates/cpl-next-check/src/call.rs:129");
        let now = Row::new("wrong-reject", "check: program:1:1: E0806: no");
        let g = groups([Changed {
            key: &k,
            was: None,
            now: &now,
            origin,
        }]);
        let shown = render(&g, 5, false);
        assert!(shown.contains(r#""origin":"crates/cpl-next-check/src/call.rs:129""#));
        assert!(shown.contains(r#""sample_dropped":0"#));
    }
}
