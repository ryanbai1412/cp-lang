//! Which range axes decls keys by their range type, and which the checker names in a body.

use super::*;

/// Whether a range axis `[lo..hi]T` is keyed by its range type, which decls makes: both ends
/// constant, or ending at a domain's count. Any other the checker names in a body.
pub fn static_axis(at: &BodyScope, re: &next::RangeExpr) -> bool {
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

/// A signature's range whose ends read top-level `let`s (R02.10.3): where it is written, the key
/// the top level fills it by, once, after those `let`s. One reading a `var` is [`var_end`]'s.
pub(super) fn top_range(cx: &TyCx, re: &next::RangeExpr, axis: bool) -> Option<Ty> {
    let (item, cell) = (&cx.item, cx.top_ranges?);
    let names: Vec<Sym> = (re.syntax().descendants())
        .filter_map(next::NameRef::cast)
        .filter_map(|n| n.ident())
        .map(|t| cx.syms.get(t.text()))
        .collect::<Option<_>>()?;
    let value = |s: Sym| cx.env.top_value(s).map(|(_, v)| v);
    if names.iter().any(|&s| value(s).is_some_and(|v| v.mutable)) {
        return None;
    }
    let reads: Vec<Sym> = names
        .iter()
        .copied()
        .filter(|&s| value(s).is_some())
        .collect();
    let named = |s: Sym| value(s).is_some() || cx.names.named(s).is_some();
    if reads.is_empty() || !names.iter().all(|&s| named(s)) {
        return None;
    }
    let at = item.at(re.syntax().span());
    let mut saved = cell.borrow_mut();
    let (next, rows) = &mut *saved;
    let row = if let Some(row) = rows.iter().find(|r| r.at == at) {
        row
    } else {
        let axis = axis.then(|| {
            let nth = *next;
            *next += 1;
            cpl_ty::ty::DomId {
                item: item.clone(),
                body: None,
                nth,
            }
        });
        rows.push(TopRange {
            at: at.clone(),
            range: crate::decls::node_ref(item, re),
            reads,
            axis,
        });
        rows.last()?
    };
    Some(match &row.axis {
        Some(d) => Ty::Dom(d.clone()),
        None => Ty::RangeOf(cpl_ty::ty::RangeRef::Top(at)),
    })
}

pub(super) fn array_key(cx: &mut TyCx, i: &Type, errors: &mut Vec<Msg>) -> Ty {
    if let Type::Range(r) = i {
        if let Some(Expr::Range(re)) = r.expr() {
            let given = cx.axes.is_some_and(|a| a.contains_key(&r.syntax().span()));
            if !given && !static_range(cx, &re) {
                return top_range(cx, &re, true).unwrap_or_else(|| {
                    said_ty(&cx.item, errors, Unbuilt::RangeIndexedArray.into())
                });
            }
        }
    }
    counted_axis(i).unwrap_or_else(|| conv(cx, i, errors))
}
