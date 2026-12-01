//! Lend marks on lowered bodies: the one place before link the new pipeline runs ownership.

use crate::inputs;
use cpl_next_ir::ir;
use cpl_next_lower as lower;
use cpl_next_own as own;
use cpl_next_ty::ty;
use std::collections::HashMap;

/// The top level's fns and globals marked lent where they lend, against what each fn they
/// call lends.
pub(crate) fn mark_top(
    d: &dyn cpl_next_decls::views::Signatures,
    top: &mut lower::Lowered,
    lends: &dyn own::LendSigs,
) {
    let mutable: Vec<bool> = top.globals.iter().map(|g| g.row.mutable).collect();
    let mut marked: Vec<ty::Ty> = top.globals.iter().map(|g| g.ty.clone()).collect();
    let order: Vec<ir::FuncKey> = top.funcs.iter().map(|f| f.key.clone()).collect();
    let mut by_key: HashMap<ir::FuncKey, ir::Func<ty::Ty>> =
        (top.funcs.drain(..)).map(|f| (f.key.clone(), f)).collect();
    lend_marks(d, &mut by_key, &mut marked, &mutable, lends);
    top.funcs = order.iter().filter_map(|k| by_key.remove(k)).collect();
    for (g, t) in top.globals.iter_mut().zip(&marked) {
        g.ty = t.clone();
    }
}

/// Marks one body group lent where it lends (`own::lend_marks`), and says what each declared
/// fn's body in it lends: the one place before link the new pipeline runs ownership, for the
/// top level, each body link reaches and each `lends` answer.
pub(crate) fn lend_marks(
    d: &dyn cpl_next_decls::views::Signatures,
    funcs: &mut HashMap<ir::FuncKey, ir::Func<ty::Ty>>,
    globals: &mut [ty::Ty],
    mutable: &[bool],
    sigs: &dyn own::LendSigs,
) -> HashMap<ty::FnId, own::LendSig> {
    own::lend_marks(&inputs::OwnView(d), funcs, globals, mutable, sigs)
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
