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
    let start = |id: &ItemId| {
        bodies
            .source(&id.at(Span::new(0, 0)))
            .span(&id.at(Span::new(0, 0)))
    };
    let mut above = None;
    (main.iter())
        .map(|(id, s)| {
            let text = bodies.source(&id.at(Span::new(0, 0)));
            let mut found = s.directive().filter(multitest);
            let mut pos = start(id).start;
            while let (None, Some(at)) =
                (&found, pos.checked_sub(1).and_then(|p| text.at_offset(p)))
            {
                pos = start(&at.item).start;
                if above.is_some_and(|a| pos <= a) {
                    break;
                }
                found = (bodies.item(&at.item))
                    .and_then(|i| i.directive())
                    .filter(multitest);
            }
            above = Some(start(id).start);
            found
        })
        .collect()
}
