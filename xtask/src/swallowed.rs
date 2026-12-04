//! Check api.no-swallowed-db: no compiler crate turns a db answer's error into a default. A db
//! read (`.get::<Q>(..)`, `.input::<I>(..)`, `.read_cycle::<Q>(..)`), past any `.map(..)`,
//! `.map_err(..)`, `.as_ref()` or `.cloned()`, goes on with `?`, a match that names its error,
//! or a pass to the driver's `answered`, which says the error in the log. It never goes on with
//! `.ok()`, `.is_ok()`, `.is_err()`, `.unwrap_or(..)`, `.unwrap_or_default()` or an
//! `.unwrap_or_else(|_| ..)`, and is never matched by `Ok(..)` alone (`matches!`, `if let`) or
//! with an `Err(_)` arm.

const READS: [&str; 3] = [".get::<", ".input::<", ".read_cycle::<"];
const PASSED: [&str; 4] = [".map(", ".map_err(", ".as_ref()", ".cloned()"];
const DROPS: [&str; 6] = [
    ".ok()",
    ".is_ok()",
    ".is_err()",
    ".unwrap_or(",
    ".unwrap_or_default()",
    ".unwrap_or_else(|_|",
];

/// The 1-based lines of `code` (comments and tests already stripped) where a db read's error
/// is dropped.
pub fn swallowed(code: &str) -> Vec<usize> {
    let mut out = Vec::new();
    for read in READS {
        for (at, _) in code.match_indices(read) {
            if dropped(code, at, at + read.len()) {
                out.push(code[..at].matches('\n').count() + 1);
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Whether the read whose `.` is at `start` and whose turbofish opens before `open` drops its
/// error.
fn dropped(code: &str, start: usize, open: usize) -> bool {
    let Some(args) = after_turbofish(code, open) else {
        return false;
    };
    if !code[args..].starts_with('(') {
        return false;
    }
    let mut end = closing(code, args, '(', ')');
    loop {
        // `(db.get::<Q>(&k)).ok()`: a read in parentheses goes on after them.
        let rest = code[end..]
            .trim_start()
            .trim_start_matches(')')
            .trim_start();
        let skipped = code.len() - rest.len();
        let Some(p) = PASSED.iter().find(|p| rest.starts_with(**p)) else {
            end = skipped;
            break;
        };
        end = match p.ends_with("()") {
            true => skipped + p.len(),
            false => closing(code, skipped + p.len() - 1, '(', ')'),
        };
    }
    let rest = &code[end..];
    if DROPS
        .iter()
        .any(|d| squeezed(rest).starts_with(&squeezed(d)))
    {
        return true;
    }
    let line_start = code[..start].rfind('\n').map_or(0, |i| i + 1);
    let before = &code[line_start..start];
    let ok_only = |b: &str| b.contains("if let Ok(") || b.contains("let Ok(");
    if before.contains("matches!(") && squeezed(rest).starts_with(",Ok(") || ok_only(before) {
        return true;
    }
    if before.trim_start().starts_with("match ") || before.contains(" match ") {
        let body = rest.trim_start();
        if body.starts_with('{') {
            let body = &body[..closing(body, 0, '{', '}')];
            return body
                .split_whitespace()
                .collect::<String>()
                .contains("Err(_)");
        }
    }
    false
}

/// `s` without whitespace, so a chain split over lines reads as one.
fn squeezed(s: &str) -> String {
    s.chars().take(80).filter(|c| !c.is_whitespace()).collect()
}

/// Where the text after the turbofish whose `<` ends at `open` starts.
fn after_turbofish(code: &str, open: usize) -> Option<usize> {
    let mut depth = 1;
    for (i, c) in code[open..].char_indices() {
        match c {
            '<' => depth += 1,
            '>' => {
                depth -= 1;
                if depth == 0 {
                    return Some(open + i + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// The end of the bracketed text whose opening bracket is the first at or after `at`.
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

#[cfg(test)]
mod tests {
    use super::swallowed;

    #[test]
    fn a_read_whose_error_is_dropped_is_found_on_its_line() {
        let dropped = [
            "let a = db.get::<Q>(&k).ok();",
            "let a = self.db.input::<Source>(f).ok().flatten();",
            "let a = db.get::<Q>(&k).unwrap_or_default();",
            "let a = db.get::<Q>(&(a, b)).unwrap_or(false);",
            "let a = db.get::<Q>(&k).unwrap_or_else(|_| 0);",
            "let a = db.get::<Q>(&k).map(|s| s.0).ok();",
            "let a = db.get::<Q<A, B>>(&k).cloned().unwrap_or_default();",
            "let a = db.get::<Q>(&k).is_ok();",
            "if matches!(db.input::<Source>(&f), Ok(Some(_))) {}",
            "if let Ok(a) = db.get::<Q>(&k) {}",
            "match db.read_cycle::<Q>(&k) {\n    Ok(a) => a,\n    Err(_) => 0,\n}",
            "match db.read_cycle::<Q>(&k) {\n    Err(E::Cycle { .. }) => 0,\n    Ok(a) | Err(_) => 1,\n}",
            "let a = (db.get::<Q>(&k))\n    .ok()\n    .flatten();",
        ];
        for code in dropped {
            assert_eq!(swallowed(code), vec![1], "{code}");
        }
        let split = "fn f() {\n    let a = db\n        .get::<Q>(&k)\n        .ok()\n        .flatten();\n}";
        assert_eq!(swallowed(split), vec![3]);
    }

    #[test]
    fn a_read_that_propagates_or_logs_its_error_is_not() {
        let kept = [
            "let a = db.get::<Q>(&k)?;",
            "let a = db.get::<Q>(&k)?.unwrap_or_default();",
            "let a = db.input::<Source>(&f)?.unwrap_or(0);",
            "let a = answered(db, db.get::<Q>(&k));",
            "let a = db.get::<Q>(&k).map(|s| s.0)?;",
            "let a = db.get::<Q>(&k).unwrap_or_else(|e| { errors.push(e); 0 });",
            "match db.read_cycle::<Q>(&k) {\n    Ok(a) => a,\n    Err(DbError::Cycle { .. }) => 0,\n    Err(e) => answered(db, Err(e)),\n}",
            "let a = names.get(&k).unwrap_or_default();",
        ];
        for code in kept {
            assert_eq!(swallowed(code), Vec::<usize>::new(), "{code}");
        }
    }
}
