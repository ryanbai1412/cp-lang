//! Local spelling is independent across function definitions.
use super::{Name, Tok, C};
use std::collections::{BTreeMap, BTreeSet};

/// Single letters already taken outside generated functions (often runtime
/// parameters) can name locals too. Exclude every word that appears in
/// any part with locals, including template parameters, and all directives.
pub(super) fn letters<'a>(
    parts: &[&mut C],
    taken: &'a BTreeSet<String>,
    directives: &BTreeSet<String>,
) -> BTreeSet<&'a String> {
    let mut letters = taken
        .iter()
        .filter(|s| {
            s.len() == 1 && s.as_bytes()[0].is_ascii_alphabetic() && !directives.contains(*s)
        })
        .collect::<BTreeSet<_>>();
    for part in parts {
        if part
            .0
            .iter()
            .any(|t| matches!(t, Tok::Name(Name::Local(_))))
        {
            for token in &part.0 {
                if let Tok::Word(w) = token {
                    letters.remove(w);
                }
            }
        }
    }
    letters
}

/// A function is one part. Give its most frequent locals the lowest
/// numbers, so all functions share the shortest spellings even when
/// earlier optimizations have left holes in the original numbering.
pub(super) fn rank(part: &mut C) {
    let mut counts = BTreeMap::new();
    for token in &part.0 {
        if let Tok::Name(Name::Local(l)) = token {
            *counts.entry(*l).or_insert(0usize) += 1;
        }
    }
    let mut order: Vec<_> = counts.into_iter().collect();
    order.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
    let ranks: BTreeMap<_, _> = order
        .into_iter()
        .enumerate()
        .map(|(i, (l, _))| (l, i))
        .collect();
    for token in &mut part.0 {
        if let Tok::Name(Name::Local(l)) = token {
            *l = ranks[l];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::{c, prepare, Style};

    #[test]
    fn local_ranks_are_dense_and_independent_in_each_definition() {
        let locals =
            |indices: &[usize]| C(indices.iter().map(|&i| Tok::Name(Name::Local(i))).collect());
        let mut a = locals(&[42, 7, 42, 6]);
        let mut b = locals(&[42, 7, 7]);
        rank(&mut a);
        rank(&mut b);
        assert_eq!(a, locals(&[0, 2, 0, 1]));
        assert_eq!(b, locals(&[1, 0, 0]));
    }

    #[test]
    fn locals_can_reuse_only_letters_outside_generated_scopes_and_directives() {
        let mut runtime = C::from("#define flag z\nint helper(int x, int y, int z);");
        let mut function = c!(
            "int {}(int {}) {{ int x = 1; return {} + x; }}",
            Name::Fn(0),
            Name::Local(0),
            Name::Local(0)
        );
        let mut record = c!(
            "struct {} {{ int {}; int {}; }};",
            Name::Struct(0),
            Name::Field(0),
            Name::Field(1)
        );
        let spelling = prepare(
            &mut [&mut runtime, &mut record, &mut function],
            Style::Compact,
        );
        assert_eq!(spelling.names[&Name::Local(0)], "y");
        assert_eq!(spelling.names[&Name::Field(0)], "y");
        assert_ne!(spelling.names[&Name::Field(1)], "y");
        assert_ne!(spelling.names[&Name::Fn(0)], "y");
        assert!(!spelling.macros.contains_key("y"));
    }
}
