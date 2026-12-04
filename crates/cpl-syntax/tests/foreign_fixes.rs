//! A foreign construct's fix, spliced with every other fix on its line, gives the CP Lang it
//! means: one construct's edits never land in another's fix.

use cpl_syntax::parse;

#[test]
fn a_bare_tuple_swap_keeps_its_parens_past_errors_on_its_right() {
    for (src, want) in [
        ("a, b = b, (long long)a\n", "(a, b) = (b, Int(a))\n"),
        ("a, b = (int)b, a\n", "(a, b) = (Int(b), a)\n"),
        ("a, b = b, c ? a : b\n", "(a, b) = (b, if c: a else: b)\n"),
    ] {
        let file = parse(src);
        let (fixed, _) = cpl_diag::splice_fixes(src, &file.diagnostics);
        assert_eq!(fixed, want, "{:?}", file.diagnostics);
    }
}
