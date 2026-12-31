//! Which locals of an instance hold a value lent for reading (`Func::lent`): a viewed param,
//! a lent item (R05.9.2) and a lent binding. Such a value stays its source's, so the instance
//! never releases or moves it (`drops`, `lower::mark_moves`) and a backend copies it as bits.

use cpl_ir::ir::{Func, Hands};
use cpl_ir::prog::CTy;

/// Sets `Func::lent` on instance `f`, its `Func::views` already set; `hands` says how each
/// instance it walks hands its items.
pub(crate) fn mark(f: &mut Func<CTy>, hands: &dyn Fn(usize) -> Option<Hands>) {
    let items = |i: usize| matches!(hands(i), Some(Hands::Lent | Hands::Steered));
    // What the body's marking found (`lend::mark`, carried by link), then the instance's own.
    let mut lent: Vec<bool> = (f.locals.iter().enumerate())
        .map(|(l, t)| f.is_lent(l) || matches!(t, CTy::Lent(_)))
        .collect();
    for (&(l, _), _) in f.params.iter().zip(&f.views).filter(|(_, &v)| v) {
        lent[l] = true;
    }
    for l in crate::drops::lent_vars(&f.body, &items) {
        lent[l] = true;
    }
    f.lent = lent;
}
