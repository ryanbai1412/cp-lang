//! Ownership over link's instances.

use super::*;

/// Ownership after link (contract 4): checks the instances link made, then settles their
/// passed places. What a body breaks as written is its own ([`crate::written`]).
pub fn after(d: &dyn OwnInputs, p: &mut Program) -> Owned {
    use cpl_next_ir::verify::{all, callees, instances, Stage};
    // A program link rejected can be partial (it stops at an instantiation that does not
    // end), so ownership has nothing sound to walk; link's error is the answer.
    let linked = p.errors.is_empty();
    if !linked {
        return Owned::default();
    }
    let fast = callees(&p.insts);
    p.errors
        .extend(all(&p.insts, Stage::Instances, &fast, p.globals.len()));
    let rows = p.global_rows.clone();
    let mut owned = run(d, p, &rows);
    if p.errors.is_empty() {
        owned.errors.extend(escape(d, p));
    }
    if p.errors.is_empty() && owned.errors.is_empty() {
        crate::pointers::keep(p, &owned.binds);
    }
    crate::place_copies(p, &owned.copies);
    let raw = instances(&p.insts, Stage::Raw, p.globals.len());
    p.errors.extend(raw);
    owned
}

/// Which instances have type or set arguments.
pub(crate) fn generic_insts(p: &Program) -> Vec<bool> {
    let mut out = vec![false; p.insts.len()];
    for (k, &i) in &p.index {
        out[i] |= !k.targs.is_empty() || !k.sets.is_empty();
    }
    out
}

fn run(d: &dyn OwnInputs, p: &Program, globals: &[cpl_next_ir::ir::GlobalRow]) -> Owned {
    let mut w = walker(d, p as &dyn Shape<CTy>, globals);
    let order = w.order();
    w.settle(&order);
    w.report = true;
    let generic = generic_insts(p);
    let lend = [codes::USED_WHILE_LENT.0, codes::LENT_ESCAPES.0];
    for &i in &order {
        let before = w.errors.len();
        w.instance(i);
        // A body's own lend errors are said before link (`item_lends`); an instance of a
        // generic body's are its type arguments', still said here.
        if !generic[i] {
            let mut at = 0;
            w.errors.retain(|m| {
                at += 1;
                at <= before || !lend.contains(&m.code.0)
            });
        }
    }
    Owned {
        errors: w.errors,
        copies: w.copies,
        binds: w.binds,
        hidden_generic_copies: w.hidden,
    }
}
