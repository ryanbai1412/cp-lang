//! Lend marks on lowered bodies: the one place before link the new pipeline runs ownership.

use crate::inputs;
use cpl_ir::ir;
use cpl_lower as lower;
use cpl_own as own;
use cpl_ty::ty;
use std::collections::BTreeMap;

/// The top level's fns and globals marked lent where they lend, against what each fn they
/// call lends.
pub(crate) fn mark_top(
    d: &dyn cpl_items::views::Signatures,
    top: &mut lower::Lowered,
    lends: &dyn own::LendSigs,
) {
    let mutable: Vec<bool> = top.globals.iter().map(|g| g.row.mutable).collect();
    let mut marked: Vec<ty::Ty> = top.globals.iter().map(|g| g.ty.clone()).collect();
    let order: Vec<ir::FuncKey> = top.funcs.iter().map(|f| f.key.clone()).collect();
    let (marked_fns, _) = lend_marks(d, top.funcs.drain(..), &mut marked, &mutable, lends);
    let mut by_key: BTreeMap<ir::FuncKey, ir::Func<ty::Ty>> = (marked_fns.into_iter())
        .map(|f| (f.key.clone(), f))
        .collect();
    top.funcs = order.iter().filter_map(|k| by_key.remove(k)).collect();
    for (g, t) in top.globals.iter_mut().zip(&marked) {
        g.ty = t.clone();
    }
}

/// Marks body group `group` lent where it lends (`own::lend_marks`), and says what each declared
/// fn's body in it lends: the one place before link the new pipeline runs ownership, for the
/// top level, each body link reaches and each `lends` answer. The bodies come back in
/// declaration order (`cpl_ir::order`), which every answer built from them inherits.
pub(crate) fn lend_marks(
    d: &dyn cpl_items::views::Signatures,
    group: impl IntoIterator<Item = ir::Func<ty::Ty>>,
    globals: &mut [ty::Ty],
    mutable: &[bool],
    sigs: &dyn own::LendSigs,
) -> (Vec<ir::Func<ty::Ty>>, BTreeMap<ty::FnId, own::LendSig>) {
    let mut by_key: BTreeMap<ir::FuncKey, ir::Func<ty::Ty>> =
        (group.into_iter()).map(|f| (f.key.clone(), f)).collect();
    let said = own::lend_marks(&inputs::OwnView(d), &mut by_key, globals, mutable, sigs);
    let mut keys: Vec<ir::FuncKey> = by_key.keys().cloned().collect();
    cpl_ir::order::sort_in(&mut keys, d);
    let marked = keys.iter().filter_map(|k| by_key.remove(k)).collect();
    (marked, said)
}

/// Whether a body of `funcs` names a global, at the root of any place it reads or writes.
pub(crate) fn names_a_global(funcs: &mut [ir::Func<ty::Ty>]) -> bool {
    use ir::Place;
    let mut named = false;
    for f in funcs {
        ir::visit_places(&mut f.body, &mut |p| {
            let mut at = &*p;
            while let Place::Field(b, _)
            | Place::Variant(b, _)
            | Place::Deref(b)
            | Place::Slot(b, _)
            | Place::Through(b) = at
            {
                at = b;
            }
            named |= matches!(at, Place::Global(_));
        });
    }
    named
}

/// Fn body `l` as the copy `key` whose read params take the lent marks `shapes` gives them
/// (ownership.md 3b.1); `None` where the body makes a lambda, whose key is its maker's.
pub(crate) fn shaped(
    l: &lower::Lowered,
    key: &ir::FuncKey,
    shapes: &[Option<ty::Ty>],
) -> Option<lower::Lowered> {
    let mut l = l.clone();
    let [f] = &mut l.funcs[..] else {
        return None;
    };
    f.key = key.clone();
    for ((local, _), s) in f.params.iter().zip(shapes) {
        if let Some(s) = s {
            f.locals[*local] = s.clone();
        }
    }
    Some(l)
}
