//! The `@!multitest` directive: a file solving several cases, each read in turn.

use super::*;

/// Whether directive `m` is `@!multitest`.
pub(super) fn multitest(m: &next::Directive) -> bool {
    let mark = m
        .name()
        .and_then(|n| cpl_syntax::grammar::Decorator::of(n.text()));
    mark == Some(cpl_syntax::grammar::Decorator::Multitest)
}

/// For each of the program's lines `main`, the `@!multitest` it starts with: its own, or one
/// heading an item between it and the line above that runs no line (a `use`, a fn, a struct),
/// which still divides the file where it is written (R01.7.5).
pub(super) fn dividers(
    bodies: &dyn views::Bodies,
    main: &[(ItemId, next::Item)],
) -> Vec<Option<next::Directive>> {
    // The file's items in order with which carry one, so an edit inside an item reruns no
    // top level: only a divider's own item is read.
    let marks = main
        .first()
        .map_or_else(Vec::new, |(id, _)| bodies.file_items(id));
    let mut above: Option<usize> = None;
    (main.iter())
        .map(|(id, s)| {
            let mut found = s.multitest();
            if let Some(k) = marks.iter().position(|(i, _)| i == id) {
                let from = above.map_or(0, |a| a + 1).min(k);
                if found.is_none() {
                    found = (marks[from..k].iter().rev())
                        .find(|(_, marked)| *marked)
                        .and_then(|(i, _)| bodies.item(i))
                        .and_then(|i| i.multitest());
                }
                above = Some(k);
            }
            found
        })
        .collect()
}

/// Whether the `@!multitest` `m` reads a count of cases: `(until_eof)` does not. `None` for
/// arguments it does not take.
pub(super) fn case_count(m: &next::Directive) -> Option<bool> {
    let args: Vec<next::Arg> = m.args().map_or_else(Vec::new, |a| a.args().collect());
    let until_eof = |a: &next::Arg| {
        a.label().is_none()
            && !a.is_mut()
            && matches!(a.value(), Some(next::Expr::Name(n))
                if n.ident().and_then(|t| MultitestArg::of(t.text())) == Some(MultitestArg::UntilEof))
    };
    match &args[..] {
        [] => Some(true),
        [a] if until_eof(a) => Some(false),
        [..] => None,
    }
}
