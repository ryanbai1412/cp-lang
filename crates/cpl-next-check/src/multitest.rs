//! The `@!multitest` directive: a file solving several cases, each read in turn.

use super::*;

/// Whether directive `m` is `@!multitest`.
pub(super) fn multitest(m: &next::Directive) -> bool {
    let mark = m
        .name()
        .and_then(|n| cpl_next_syntax::grammar::Decorator::of(n.text()));
    mark == Some(cpl_next_syntax::grammar::Decorator::Multitest)
}
