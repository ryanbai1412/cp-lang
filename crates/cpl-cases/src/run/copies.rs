//! Compare the case's copy budget against the same optimized program
//! the C++ backend receives. Only annotated cases need a second build.
use super::*;

pub(super) fn check_count(path: &Path, text: &str, limit: Duration) -> Option<Said> {
    let counts = crate::header_values(text, "copies:");
    let expected = match counts.as_slice() {
        [] => return None,
        [n] => n.parse::<u64>().ok(),
        _ => None,
    };
    let Some(expected) = expected else {
        return Some(check(
            "bad-header",
            "expected one nonnegative integer in `// copies: N`".into(),
        ));
    };
    let ran = next(path, &["--copies"], &[], limit);
    verdict(path, expected, ran)
}

fn verdict(path: &Path, expected: u64, ran: Ran) -> Option<Said> {
    let detail = match ran.status {
        None => return Some(check("timeout", timed_out(path, "copies"))),
        Some(0) => match ran.stdout.trim().parse::<u64>() {
            Ok(n) if n == expected => return None,
            Ok(n) => format!("expected {expected} deep copies, found {n}"),
            Err(_) => format!("invalid copy count: {:?}", ran.stdout),
        },
        Some(_) => format!("copy census failed: {}", ran.stderr.trim()),
    };
    Some(check("wrong-output", detail))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_counts_never_run_the_compiler() {
        let path = Path::new("missing.cp");
        for text in [
            "// copies: -1",
            "// copies: abc",
            "// copies: 1\n// copies: 2",
        ] {
            assert_eq!(
                check_count(path, text, Duration::ZERO).unwrap().verdict,
                "bad-header"
            );
        }
        assert!(check_count(path, "print(0)\n// copies: 1", Duration::ZERO).is_none());
    }

    #[test]
    fn the_static_count_must_match_exactly() {
        let check = |expected, out: &str| {
            verdict(
                Path::new("test.cp"),
                expected,
                Ran {
                    status: Some(0),
                    stdout: out.to_owned(),
                    stderr: String::new(),
                },
            )
        };
        assert!(check(0, "0\n").is_none());
        assert_eq!(check(0, "1").unwrap().verdict, "wrong-output");
        assert!(check(2, "2\n").is_none());
        for out in ["1", "3", ""] {
            assert_eq!(check(2, out).unwrap().verdict, "wrong-output");
        }
    }
}
