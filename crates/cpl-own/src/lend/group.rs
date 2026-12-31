//! A body group marked as a whole: the top level's, a fn's or a lent copy's (ownership.md 3b).
use super::{mark, LendSig, LendSigs};
use crate::inputs::Cx;
use cpl_ir::ir::{Func, FuncKey, GlobalDecl, Place};
use cpl_ty::ty::{FnId, Ty};
use std::collections::BTreeMap;

/// Marks body group `group` lent where it lends, and says what each declared fn's body in it
/// lends: the one place before link that ownership marks values, for the top level, each body
/// link reaches and each `lends` answer. The bodies come back in declaration order
/// (`cpl_ir::order`), which every answer built from them inherits.
pub fn mark_group(
    d: &dyn Cx,
    group: impl IntoIterator<Item = Func<Ty>>,
    globals: &mut [Ty],
    mutable: &[bool],
    sigs: &dyn LendSigs,
) -> (Vec<Func<Ty>>, BTreeMap<FnId, LendSig>) {
    let mut by_key: BTreeMap<FuncKey, Func<Ty>> =
        (group.into_iter()).map(|f| (f.key.clone(), f)).collect();
    let said = mark(d, &mut by_key, globals, mutable, sigs);
    let mut keys: Vec<FuncKey> = by_key.keys().cloned().collect();
    cpl_ir::order::sort_in(&mut keys, d);
    let marked = keys.iter().filter_map(|k| by_key.remove(k)).collect();
    (marked, said)
}

/// The top level's fns and globals marked lent where they lend, against what each fn they
/// call lends; the fns keep their order.
pub fn mark_top(
    d: &dyn Cx,
    funcs: &mut Vec<Func<Ty>>,
    globals: &mut [GlobalDecl<Ty>],
    sigs: &dyn LendSigs,
) {
    let mutable: Vec<bool> = globals.iter().map(|g| g.row.mutable).collect();
    let mut marked: Vec<Ty> = globals.iter().map(|g| g.ty.clone()).collect();
    let order: Vec<FuncKey> = funcs.iter().map(|f| f.key.clone()).collect();
    let (marked_fns, _) = mark_group(d, funcs.drain(..), &mut marked, &mutable, sigs);
    let mut by_key: BTreeMap<FuncKey, Func<Ty>> = (marked_fns.into_iter())
        .map(|f| (f.key.clone(), f))
        .collect();
    *funcs = order.iter().filter_map(|k| by_key.remove(k)).collect();
    for (g, t) in globals.iter_mut().zip(marked) {
        g.ty = t;
    }
}

/// Whether a body of `funcs` names a global, at the root of any place it reads or writes: only
/// such a body reads the marks the top level puts in the globals.
pub fn names_a_global(funcs: &mut [Func<Ty>]) -> bool {
    let mut named = false;
    for f in funcs {
        cpl_ir::ir::visit_places(&mut f.body, &mut |p| {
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

/// Fn body `funcs` as the copy `key` whose read params take the lent marks `shapes` gives them
/// (ownership.md 3b.1); `None` where the body makes a lambda, whose key is its maker's.
pub fn lent_copy(funcs: &[Func<Ty>], key: &FuncKey, shapes: &[Option<Ty>]) -> Option<Func<Ty>> {
    let [f] = funcs else {
        return None;
    };
    let mut f = f.clone();
    f.key = key.clone();
    for ((local, _), s) in f.params.iter().zip(shapes) {
        if let Some(s) = s {
            f.locals[*local] = s.clone();
        }
    }
    Some(f)
}
