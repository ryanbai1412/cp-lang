//! What a bare name names beyond a module's own names: the variants of the enums in view.
use super::{Names, Shapes};
use crate::decls::{ModId, Named};
use crate::sym::Sym;
use cpl_ty::ty::StructId;

/// The variant a bare `name` names in module `m` (R02.7.1): that of the one enum in `m`'s view
/// with a variant so named, when the name is upper-case and no fn, struct or const there has it;
/// one the prelude or a `use` brings gives way to an enum `m` declares.
pub fn bare_variant(
    names: &dyn Names,
    shapes: &dyn Shapes,
    m: ModId,
    name: Sym,
) -> Option<(StructId, usize)> {
    let upper = shapes
        .text(name)
        .starts_with(|c: char| c.is_ascii_uppercase());
    if !upper {
        return None;
    }
    let own = |n: Sym, x: Named| names.export(m, n).is_some_and(|(e, _)| e == x);
    // A name the prelude or a `use` brings gives way to a variant of an enum `m` declares, as
    // any local name shadows it (R11.2.3).
    let local_only = match names.named(m, name) {
        Some(x @ (Named::Fn(_) | Named::Struct(_) | Named::Const(_))) if own(name, x) => {
            return None
        }
        Some(Named::Fn(_) | Named::Struct(_) | Named::Const(_)) => true,
        Some(
            Named::Trait(_)
            | Named::Alias(_)
            | Named::Refused(_)
            | Named::Context(_)
            | Named::Module(_),
        )
        | None => false,
    };
    let mut found: Vec<(StructId, usize, bool)> = (names.names(m).into_iter())
        .filter_map(|(n, x)| match x {
            Named::Struct(_) if local_only && !own(n, x) => None,
            Named::Struct(e) => Some((e, shapes.variant(e, name)?, own(n, x))),
            Named::Fn(_)
            | Named::Trait(_)
            | Named::Alias(_)
            | Named::Refused(_)
            | Named::Const(_)
            | Named::Context(_)
            | Named::Module(_) => None,
        })
        .collect();
    // An enum `m` declares shadows the prelude's of the same variant name (R11.2.3).
    if found.iter().any(|f| f.2) {
        found.retain(|f| f.2);
    }
    let one = found.first().map(|f| (f.0, f.1))?;
    found.iter().all(|f| (f.0, f.1) == one).then_some(one)
}

/// Every variant a bare name names in module `m` (`bare_variant`), by name.
pub fn bare_variants(
    names: &dyn Names,
    shapes: &dyn Shapes,
    m: ModId,
) -> Vec<(Sym, StructId, usize)> {
    let enums = (names.names(m).into_iter()).filter_map(|(_, x)| match x {
        Named::Struct(e) => Some(e),
        Named::Fn(_)
        | Named::Trait(_)
        | Named::Alias(_)
        | Named::Refused(_)
        | Named::Const(_)
        | Named::Context(_)
        | Named::Module(_) => None,
    });
    let variants = enums.flat_map(|e| {
        let named = shapes.variants(e).into_iter().enumerate();
        named.map(move |(i, v)| (v, e, i))
    });
    let mut out: Vec<_> = variants
        .filter(|&(v, e, i)| bare_variant(names, shapes, m, v) == Some((e, i)))
        .collect();
    out.sort_by(|a, b| shapes.text(a.0).cmp(shapes.text(b.0)));
    out.dedup();
    out
}
