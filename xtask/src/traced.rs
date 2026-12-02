//! Check arch.traced: compiler work goes through the chokepoints that trace it, so a new query
//! or optimizer pass shows in `--log` without a log line of its own (signals.md 4.2).

/// Calls in one file's code that skip a chokepoint: a query's `compute` called outside the
/// database (which memoizes and traces each computation), or an optimizer pass in
/// `optimize_one` handed the fn outside `pass` (which says whether the pass changed it).
pub fn bypasses(krate: &str, key: &str, code: &str) -> usize {
    let computes = match krate {
        "cpl-next-db" => 0,
        _ => (code.lines())
            .filter(|l| l.contains("::compute(") && !l.contains("fn compute"))
            .count(),
    };
    let passes = match key.ends_with("cpl-next-opt/src/lib.rs") {
        true => body_of(code, "fn optimize_one(").map_or(0, unpassed),
        false => 0,
    };
    computes + passes
}

/// The braced body of the first fn whose text starts with `head`.
fn body_of<'a>(code: &'a str, head: &str) -> Option<&'a str> {
    let start = code.find(head)?;
    let open = start + code[start..].find('{')?;
    Some(&code[open..closing(code, open, '{', '}')])
}

/// The end of the bracketed text opening at `at`.
fn closing(code: &str, at: usize, open: char, close: char) -> usize {
    let mut depth = 0;
    for (i, c) in code[at..].char_indices() {
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return at + i + 1;
            }
        }
    }
    code.len()
}

/// The places `body` hands the fn `f` to a call outside every `pass(..)`. `visit_places` there
/// only counts uses.
fn unpassed(body: &str) -> usize {
    let mut rest = String::new();
    let mut i = 0;
    while let Some(at) = body[i..].find("pass(") {
        let s = i + at;
        let word = body[..s].ends_with(|c: char| c.is_alphanumeric() || c == '_');
        let end = if word {
            s + 5
        } else {
            closing(body, s + 4, '(', ')')
        };
        rest.push_str(&body[i..if word { end } else { s }]);
        i = end;
    }
    rest.push_str(&body[i..]);
    let handed: usize = ["(&mut f)", "(&mut f,", "(&mut f.body)", "(&mut f.body,"]
        .iter()
        .map(|p| rest.matches(p).count())
        .sum();
    handed - rest.matches("visit_places(&mut f.body,").count()
}

#[cfg(test)]
mod tests {
    use super::bypasses;

    #[test]
    fn a_query_computed_outside_the_database_is_a_bypass() {
        let code = "fn compute(db: &Db) {}\nlet v = Items::compute(db, &k);\n";
        assert_eq!(bypasses("cpl-next", "crates/cpl-next/src/a.rs", code), 1);
        assert_eq!(
            bypasses("cpl-next-db", "crates/cpl-next-db/src/db.rs", code),
            0
        );
    }

    #[test]
    fn an_optimizer_pass_outside_pass_is_a_bypass() {
        let key = "crates/cpl-next-opt/src/lib.rs";
        let traced = "fn optimize_one(f: F) {\n    pass(log, \"fold\", &mut f, |f| fold(&mut f.body));\n    visit_places(&mut f.body, &mut |p| n += 1);\n}\n";
        assert_eq!(bypasses("cpl-next-opt", key, traced), 0);
        let skipped =
            "fn optimize_one(f: F) {\n    fold(&mut f.body, &flags);\n    bypass(&mut f);\n}\n";
        assert_eq!(bypasses("cpl-next-opt", key, skipped), 2);
    }
}
