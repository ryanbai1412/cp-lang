//! The checker's state numbers in tests/metrics.toml (plan/next/design/check.md, K0), counted
//! from cpl-check's source by `xtask arch` so each may only fall:
//!
//! - `check.error-sites`: the places outside tests that make a `Ty::Error`. A `Ty::Error` a
//!   pattern matches (`matches!`, a match arm, `if let`) or a comparison reads makes none.
//! - `check.infer-fields`: the fields of the inference state, `Infer` and its `Body`.
//! - `check.error-pending`: the `Cause::Pending`s outside tests in any crate, the error sites
//!   K3b has still to classify (check.md 8).
//! - `check.no-error-count`: the watermarks into a body's diagnostics outside tests in
//!   cpl-check: a read of their count (`errors.len()`) or a `Sink` position (`sink.here()`),
//!   which causes each node carries and a fresh `Sink` per body replace (check.md 4.2, 5.3, K3b).
//! - `check.bool-compare`: the comparisons outside unify.rs in cpl-check whose answer is a bare
//!   `bool` (`.unify(..)`, `.fits(..)`), which say neither what differed nor whether an earlier
//!   error did; K4 moves each to a `Clash` (`unify_or_clash`, `unify_said`), or to `guide` where
//!   only inference is led and the later use says any mismatch.
//! - `check.why-unsaid`: the `Why::Unsaid`s outside tests in cpl-check, the coercions whose
//!   mismatch cannot yet say what wanted the type (check.md 4.3, K4).
use std::path::Path;

pub const ERROR_SITES: &str = "check.error-sites";
pub const INFER_FIELDS: &str = "check.infer-fields";
pub const ERROR_PENDING: &str = "check.error-pending";
pub const ERROR_COUNT: &str = "check.no-error-count";
pub const BOOL_COMPARE: &str = "check.bool-compare";
pub const WHY_UNSAID: &str = "check.why-unsaid";
const SRC: &str = "crates/cpl-check/src";
/// The structs holding the inference state: K5 replaces them with `Solver`, `Env` and `Sink`,
/// and renames them here.
const STATE: [&str; 2] = ["Infer", "Body"];

/// `[(check.error-sites, n), (check.infer-fields, n), (check.error-pending, n),
/// (check.no-error-count, n), (check.bool-compare, n), (check.why-unsaid, n)]`, or why a number can't be counted.
pub fn measure(root: &Path) -> Result<[(&'static str, u64); 6], String> {
    let (mut sites, mut counts, mut bools, mut unsaid) = (0, 0, 0, 0);
    let mut fields = STATE.map(|_| None::<u64>);
    for file in crate::exit::files(&root.join(SRC), "rs") {
        let text =
            std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let toks = untested(&tokens(&text));
        sites += error_sites(&toks);
        counts +=
            path_sites(&toks, &["errors", ".", "len"]) + path_sites(&toks, &["sink", ".", "here"]);
        unsaid += path_sites(&toks, &["Why", "::", "Unsaid"]);
        if !file.ends_with("unify.rs") {
            bools +=
                path_sites(&toks, &[".", "unify", "("]) + path_sites(&toks, &[".", "fits", "("]);
        }
        for (n, name) in fields.iter_mut().zip(STATE) {
            if let Some(k) = struct_fields(&toks, name) {
                if n.replace(k).is_some() {
                    return Err(format!("{INFER_FIELDS}: two `struct {name}`s in {SRC}"));
                }
            }
        }
    }
    let mut total = 0;
    for (n, name) in fields.into_iter().zip(STATE) {
        total += n.ok_or_else(|| {
            format!("{INFER_FIELDS}: no `struct {name}` in {SRC}; name the inference state's structs in xtask/src/checkstate.rs")
        })?;
    }
    let mut pending = 0;
    for file in crate::exit::files(&root.join("crates"), "rs") {
        let rel = file.strip_prefix(root).unwrap_or(&file);
        if rel.iter().any(|c| c == "tests" || c == "tests.rs") {
            continue;
        }
        let text =
            std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        // Both identifiers must occur verbatim, even if comments separate the tokens.
        if text.contains("Pending") && text.contains("Cause") {
            pending += path_sites(&untested(&tokens(&text)), &["Cause", "::", "Pending"]);
        }
    }
    Ok([
        (ERROR_SITES, sites),
        (INFER_FIELDS, total),
        (ERROR_PENDING, pending),
        (ERROR_COUNT, counts),
        (BOOL_COMPARE, bools),
        (WHY_UNSAID, unsaid),
    ])
}

/// The places `toks` names `path`, a run of tokens.
pub(crate) fn path_sites(toks: &[&str], path: &[&str]) -> u64 {
    toks.windows(path.len()).filter(|w| w == &path).count() as u64
}

/// `text`'s Rust tokens with comments dropped and each literal one `""` or `''` token.
pub(crate) fn tokens(text: &str) -> Vec<&str> {
    const PUNCT: [&str; 25] = [
        "..=", "...", "<<=", ">>=", "::", "=>", "==", "!=", "<=", ">=", "&&", "||", "->", "..",
        "+=", "-=", "*=", "/=", "%=", "^=", "&=", "|=", "<<", ">>", "#!",
    ];
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    while i < b.len() {
        let rest = &text[i..];
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if rest.starts_with("//") {
            i += rest.find('\n').unwrap_or(rest.len());
        } else if rest.starts_with("/*") {
            let mut depth = 0;
            while i < b.len() {
                if b[i..].starts_with(b"/*") {
                    depth += 1;
                    i += 2;
                } else if b[i..].starts_with(b"*/") {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
        } else if let Some(n) = raw_string(rest) {
            i += n;
            out.push("\"\"");
        } else if c == b'"' || rest.starts_with("b\"") {
            i += if c == b'"' { 1 } else { 2 };
            while i < b.len() && b[i] != b'"' {
                i += if b[i] == b'\\' { 2 } else { 1 };
            }
            i += 1;
            out.push("\"\"");
        } else if c == b'\'' || rest.starts_with("b'") {
            let at = i + if c == b'\'' { 1 } else { 2 };
            let mut chars = text[at..].chars();
            match (chars.next(), chars.next()) {
                (Some('\\'), _) => {
                    i = at + 1 + text[at + 1..].find('\'').map_or(0, |k| k + 1);
                    out.push("''");
                }
                (Some(ch), Some('\'')) => {
                    i = at + ch.len_utf8() + 1;
                    out.push("''");
                }
                _ => {
                    let end = (at..b.len()).find(|&k| !word(b[k])).unwrap_or(b.len());
                    out.push(&text[i..end]);
                    i = end;
                }
            }
        } else if word(c) {
            let end = (i..b.len()).find(|&k| !word(b[k])).unwrap_or(b.len());
            out.push(&text[i..end]);
            i = end;
        } else if let Some(p) = PUNCT.iter().find(|p| rest.starts_with(*p)) {
            out.push(*p);
            i += p.len();
        } else {
            let ch = rest.chars().next().unwrap();
            out.push(&rest[..ch.len_utf8()]);
            i += ch.len_utf8();
        }
    }
    out
}

/// The length of the raw string `rest` starts with: `r"…"`, `r#"…"#`, `br#"…"#`.
fn raw_string(rest: &str) -> Option<usize> {
    let body = rest.strip_prefix("br").or_else(|| rest.strip_prefix('r'))?;
    let hashes = body.len() - body.trim_start_matches('#').len();
    let inner = body[hashes..].strip_prefix('"')?;
    let close = format!("\"{}", "#".repeat(hashes));
    let end = inner.find(&close)?;
    Some(rest.len() - inner.len() + end + close.len())
}

/// `toks` without each `#[cfg(test)]` item.
fn untested<'a>(toks: &[&'a str]) -> Vec<&'a str> {
    let pairs = pairs(toks);
    let mut out = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if toks[i..].starts_with(&["#", "[", "cfg", "(", "test", ")", "]"]) {
            i += 7;
            while i < toks.len() && toks[i] != ";" && toks[i] != "{" {
                i += 1;
            }
            i = pairs.get(i).copied().flatten().unwrap_or(i) + 1;
            continue;
        }
        out.push(toks[i]);
        i += 1;
    }
    out
}

fn opener(t: &str) -> bool {
    matches!(t, "(" | "[" | "{")
}

fn closer(t: &str) -> bool {
    matches!(t, ")" | "]" | "}")
}

/// Each bracket's partner.
pub(crate) fn pairs(toks: &[&str]) -> Vec<Option<usize>> {
    let mut out = vec![None; toks.len()];
    let mut open = Vec::new();
    for (k, t) in toks.iter().enumerate() {
        if opener(t) {
            open.push(k);
        } else if closer(t) {
            if let Some(o) = open.pop() {
                out[o] = Some(k);
                out[k] = Some(o);
            }
        }
    }
    out
}

/// Each token's innermost enclosing opener.
fn enclosing(toks: &[&str]) -> Vec<Option<usize>> {
    let mut out = vec![None; toks.len()];
    let mut open: Vec<usize> = Vec::new();
    for (k, t) in toks.iter().enumerate() {
        if closer(t) {
            open.pop();
        }
        out[k] = open.last().copied();
        if opener(t) {
            open.push(k);
        }
    }
    out
}

/// How many `Ty::Error`s in `toks` make a type rather than match or compare one.
fn error_sites(toks: &[&str]) -> u64 {
    let pairs = pairs(toks);
    let encl = enclosing(toks);
    let mut n = 0;
    for i in 0..toks.len().saturating_sub(2) {
        if toks[i] != "Ty" || toks[i + 1] != "::" || toks[i + 2] != "Error" {
            continue;
        }
        let mut end = i + 3;
        if toks.get(end) == Some(&"(") {
            end = pairs[end].map_or(end, |c| c + 1);
        }
        let compared = |t: Option<&&str>| matches!(t, Some(&"==" | &"!="));
        if compared(i.checked_sub(1).map(|k| &toks[k]))
            || compared(toks.get(end))
            || in_matches(toks, &encl, i)
            || matched(toks, &pairs, &encl, i, end)
        {
            continue;
        }
        n += 1;
    }
    n
}

/// Whether `toks[i]` is in a `matches!`'s pattern.
fn in_matches(toks: &[&str], encl: &[Option<usize>], i: usize) -> bool {
    let mut at = i;
    while let Some(o) = encl[at] {
        if toks[o] == "{" {
            return false;
        }
        let comma = (o + 1..at).any(|k| toks[k] == "," && encl[k] == Some(o));
        if toks[o] == "(" && o >= 2 && toks[o - 1] == "!" && toks[o - 2] == "matches" && comma {
            return true;
        }
        at = o;
    }
    false
}

/// Whether the expression or pattern `toks[i..end]` sits in is a pattern: one an arm's `=>` or a
/// `let`'s `=` follows, or that a comparison reads.
fn matched(
    toks: &[&str],
    pairs: &[Option<usize>],
    encl: &[Option<usize>],
    i: usize,
    end: usize,
) -> bool {
    let mut level = encl[i];
    let mut guard = false;
    let mut k = end;
    while k < toks.len() {
        let t = toks[k];
        match t {
            "=>" | "=" => return true,
            "==" | "!=" if !guard => return true,
            "if" => guard = true,
            ";" | "{" => return false,
            "," if level.is_none_or(|o| toks[o] == "{") => return false,
            "}" => return false,
            ")" | "]" => level = pairs[k].and_then(|o| encl[o]),
            "(" | "[" => {
                k = pairs[k].unwrap_or(k);
            }
            _ => {}
        }
        k += 1;
    }
    false
}

/// The number of named fields of `struct name { … }` in `toks`.
pub(crate) fn struct_fields(toks: &[&str], name: &str) -> Option<u64> {
    let at =
        (0..toks.len().saturating_sub(1)).find(|&k| toks[k] == "struct" && toks[k + 1] == name)?;
    let open = (at..toks.len()).find(|&k| matches!(toks[k], "{" | ";" | "("))?;
    if toks[open] != "{" {
        return None;
    }
    let pairs = pairs(toks);
    let close = pairs[open]?;
    let mut n = 0;
    let mut k = open + 1;
    while k < close {
        if opener(toks[k]) {
            k = pairs[k].unwrap_or(k);
        } else if toks[k] == ":"
            && k > open + 1
            && toks[k - 1]
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_')
        {
            n += 1;
        }
        k += 1;
    }
    Some(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sites(src: &str) -> u64 {
        error_sites(&untested(&tokens(src)))
    }

    #[test]
    fn comments_between_tokens_may_contain_unicode() {
        assert_eq!(sites("Ty /* nested /* → */ */ :: Error"), 1);
        assert_eq!(sites("/* unfinished → Ty::Error"), 0);
    }

    #[test]
    fn a_pending_counts_where_code_names_it() {
        let src = "let t = Ty::Error(Cause::Pending); // Cause::Pending\n\
                   let s = \"Cause::Pending\"; let u = ty::Cause::Pending;\n\
                   #[cfg(test)]\nmod tests { fn f() -> Cause { Cause::Pending } }";
        assert_eq!(
            path_sites(&untested(&tokens(src)), &["Cause", "::", "Pending"]),
            2
        );
    }

    #[test]
    fn a_count_read_is_one_of_the_diagnostics_vec() {
        let src = "let n = self.errors.len(); if cx.errors.len() > n {} let k = errs.len();\n\
                   let m = cx.sink.here(); let h = self.here();\n\
                   #[cfg(test)]\nmod tests { fn f(e: &C) -> usize { e.errors.len() } }";
        let toks = untested(&tokens(src));
        assert_eq!(path_sites(&toks, &["errors", ".", "len"]), 2);
        assert_eq!(path_sites(&toks, &["sink", ".", "here"]), 1);
    }

    #[test]
    fn a_site_makes_an_error_and_a_pattern_or_comparison_makes_none() {
        for made in [
            "let t = Ty::Error;",
            "S { ty: Ty::Error, span }",
            "S { span, ty: Ty::Error }",
            "match t { _ => Ty::Error, Ty::Int => x }",
            "x.unwrap_or(Ty::Error).f();",
            "self.tys[*x] = Some(Ty::Error);",
            "vec![Ty::Error; n.len()]",
            "return mk(TK::Error, Ty::Error);",
            "let (a, b) = (Ty::Error, x);",
            "if c { Ty::Error } else { t }",
            "f(&Ty::Error, |x| x)",
            "let t = Ty::Error(Cause::Said(d));",
        ] {
            assert_eq!(sites(made), 1, "{made}");
        }
        for read in [
            "if matches!(rt, Ty::Error | Ty::Var(_)) {}",
            "!matches!(t, Some(Ty::Error))",
            "match t { Ty::Error => 1, _ => 2 }",
            "match t { None | Some(Ty::Var(_) | Ty::Error) => o }",
            "match p { (Ty::Var(x), Ty::Error) | (Ty::Error, Ty::Var(x)) => {} }",
            "match t { Ty::Error if a == b => 1 }",
            "if let Some(Ty::Error) = t {}",
            "if self.shallow(t) == Ty::Error {}",
            "if Ty::Error != t {}",
            "match t { Ty::Error(_) => 1 }",
            "// Ty::Error\n/* Ty::Error */ let s = \"Ty::Error\"; let r = r#\"Ty::Error\"#;",
            "#[cfg(test)]\nmod tests { fn f() -> Ty { Ty::Error } }",
        ] {
            assert_eq!(sites(read), 0, "{read}");
        }
        assert_eq!(sites("let c = 'x'; let l: &'a T = f(Ty::Error);"), 1);
    }

    #[test]
    fn a_struct_counts_its_named_fields() {
        let toks = tokens(
            "struct Infer<'a> {\n    /// doc: not a field\n    items: &'a dyn Items,\n    \
             #[allow(x)] pub(crate) m: HashMap<(FnId, usize), Vec<Member>>,\n    \
             zonking: std::cell::RefCell<Vec<usize>>,\n}\nstruct Pair(u8, u8);",
        );
        assert_eq!(struct_fields(&toks, "Infer"), Some(3));
        assert_eq!(struct_fields(&toks, "Pair"), None);
        assert_eq!(struct_fields(&toks, "Body"), None);
    }

    #[test]
    fn the_checker_is_measured() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let [(_, sites), (_, fields), (_, pending), (_, counts), (_, bools), (_, unsaid)] =
            measure(root).unwrap();
        assert!(sites > 0 && fields > 0 && counts > 0 && unsaid > 0);
        assert_eq!(pending, 0, "`Cause::Pending` is deleted");
        assert_eq!(bools, 0, "every comparison outside unify answers a clash");
    }
}
