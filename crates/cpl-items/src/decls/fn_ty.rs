//! A written fn type, `(A, mut B) -> R` or `A -> lends R` (R06.2, R05.10.18).
use super::field_sets::slot;
use super::tyconv::{conv, unbuilt, TyCx};
use super::*;
use cpl_syntax::ast::{self as next, Type};

pub(super) fn conv_fn(cx: &mut TyCx, f: &next::FnType, errors: &mut Vec<Msg>) -> Ty {
    let ps = match f.param() {
        Some(Type::Tuple(ts)) => (ts.elems().into_iter())
            .map(|(m, x)| {
                let x = conv(cx, &x, errors);
                match m {
                    true => Ty::Mut(Box::new(x)),
                    false => x,
                }
            })
            .collect(),
        Some(p) => vec![conv(cx, &p, errors)],
        None => Vec::new(),
    };
    let r = match f.ret() {
        Some(r) if r.is_yields() => unbuilt(&cx.item, "Yields", errors),
        Some(r) => {
            let t = r.ty().map_or(Ty::Unit, |t| conv(cx, &t, errors));
            match r.lends() {
                true => Ty::Lends(Box::new(t)),
                false => t,
            }
        }
        None => Ty::Unit,
    };
    let set = slot(cx);
    Ty::Fn(ps, Box::new(r), set)
}
