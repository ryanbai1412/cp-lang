//! Which range axes decls keys by their range type, and which the checker names in a body.

use super::*;

/// Whether a range axis `[lo..hi]T` is keyed by its range type, which decls makes: both ends
/// constant, or ending at a domain's count. Any other the checker names in a body.
pub fn static_axis(
    tables: &dyn TypeTables,
    names: &dyn Names,
    syms: &dyn crate::sym::SymLookup,
    m: ModId,
    generics: &[Sym],
    doms: Doms,
    re: &next::RangeExpr,
) -> bool {
    let at = BodyScope {
        tables,
        names,
        syms,
        m,
        generics,
        doms,
        scoped: &unscoped,
        item: None,
        seen: None,
    };
    at.run(|cx, _| static_range(cx, re)).0
}

pub(super) fn static_range(cx: &TyCx, re: &next::RangeExpr) -> bool {
    // A question asked before the type is converted: the conversion reads these names again.
    let cx = &TyCx {
        seen: None,
        ..cx.clone()
    };
    let constant = (re.lo().zip(re.hi()))
        .is_some_and(|(l, h)| const_int(cx, &l).is_some() && const_int(cx, &h).is_some());
    constant || count_axis(cx, re)
}

/// `[0..V.count - 1]T`: an axis ending at a domain's count, keyed by that range type (R04.3.4).
fn count_axis(cx: &TyCx, re: &next::RangeExpr) -> bool {
    count_end(cx, re.lo().as_ref(), re.hi().as_ref(), re.is_inclusive()).is_some_and(
        |(_, d, m, _)| {
            is_type_name(cx, &d)
                && cx
                    .syms
                    .get(m.text())
                    .and_then(|m| cx.env.getter(m))
                    .is_some()
        },
    )
}
