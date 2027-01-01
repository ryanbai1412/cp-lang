//! A body group marked as a whole: the top level's, a fn's or a lent copy's (ownership.md 3b).
use super::{mark, LendSig, LendSigs};
use crate::inputs::Cx;
use cpl_ir::ir::{Func, FuncKey, GlobalDecl};
use cpl_ty::ty::{FnId, Ty};
use std::collections::BTreeMap;

/// Marks body group `group` lent where it lends, and says what each declared fn's body in it
/// lends: the one place before link that ownership marks values, for the top level, each body
/// link reaches and each `lends` answer. The bodies come back in declaration order
/// (`cpl_ir::order`), which every answer built from them inherits.
pub fn mark_group(
    d: &dyn Cx,
    group: impl IntoIterator<Item = Func<Ty>>,
    globals: &[GlobalDecl<Ty>],
    sigs: &dyn LendSigs,
) -> Vec<Func<Ty>> {
    let mut by_key: BTreeMap<FuncKey, Func<Ty>> =
        (group.into_iter()).map(|f| (f.key.clone(), f)).collect();
    let mut types: Vec<Ty> = globals.iter().map(|g| g.ty.clone()).collect();
    mark(d, &mut by_key, &mut types, globals, sigs);
    let mut keys: Vec<FuncKey> = by_key.keys().cloned().collect();
    cpl_ir::order::sort_in(&mut keys, d);
    keys.iter().filter_map(|k| by_key.remove(k)).collect()
}

/// Marks below the result or yielded item travel in struct arguments and field layouts.
/// A scalar result cannot carry them. Reading the body's callees or globals
/// in that case would put unrelated calls into the same query cycle.
pub fn signature(
    d: &dyn Cx,
    funcs: &[Func<Ty>],
    id: FnId,
    shapes: &[Option<Ty>],
    sigs: &dyn LendSigs,
) -> Option<LendSig> {
    let f = funcs.iter().find(|f| f.key == FuncKey::Decl(id))?;
    let slots = |t: &Ty| matches!(t.unlent(), Ty::Struct(..));
    if !slots(&f.ret) && !f.region.as_ref().is_some_and(|(_, y)| slots(y)) {
        return Some(super::sig_of(f, f));
    }
    // Use the same parameter layouts as the body link reaches. A read
    // parameter can carry a borrow through a concrete return field.
    if !shapes.is_empty() {
        let key = FuncKey::Lent(id, FuncKey::lent_id(id, shapes));
        if let Some(copy) = lent_copy(funcs, &key, shapes) {
            let group = mark_group(d, [copy], &[], sigs);
            return Some(super::sig_of(f, group.first()?));
        }
    }
    let group = mark_group(d, funcs.iter().cloned(), &[], sigs);
    let marked = group.iter().find(|m| m.key == f.key)?;
    Some(super::sig_of(f, marked))
}

/// The top level's fns and globals marked lent where they lend, against what each fn they
/// call lends; the fns keep their order.
pub fn mark_top(
    d: &dyn Cx,
    funcs: &mut Vec<Func<Ty>>,
    globals: &mut [GlobalDecl<Ty>],
    sigs: &dyn LendSigs,
) {
    let mut marked: Vec<Ty> = globals.iter().map(|g| g.ty.clone()).collect();
    let order: Vec<FuncKey> = funcs.iter().map(|f| f.key.clone()).collect();
    let mut by_key: BTreeMap<_, _> = funcs.drain(..).map(|f| (f.key.clone(), f)).collect();
    mark(d, &mut by_key, &mut marked, globals, sigs);
    funcs.extend(order.iter().filter_map(|k| by_key.remove(k)));
    for (g, t) in globals.iter_mut().zip(marked) {
        g.ty = t;
    }
}

/// Fn body `funcs` as the copy `key` whose read params take the lent marks `shapes` gives them
/// (ownership.md 3b.1). A captureless lambda (including a default argument)
/// has the same layout in every copy and link can reach it through its maker.
/// A capture can depend on the parameter marks and needs its own lambda key.
pub fn lent_copy(funcs: &[Func<Ty>], key: &FuncKey, shapes: &[Option<Ty>]) -> Option<Func<Ty>> {
    if funcs.iter().any(|f| f.n_captures != 0) {
        return None;
    };
    let original = FuncKey::Decl(key.decl()?);
    let mut f = funcs.iter().find(|f| f.key == original)?.clone();
    f.key = key.clone();
    for ((local, _), s) in f.params.iter().zip(shapes) {
        if let Some(s) = s {
            f.locals[*local] = s.clone();
        }
    }
    Some(f)
}
