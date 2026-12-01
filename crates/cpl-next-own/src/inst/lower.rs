//! Ownership's lowering of link's instances.

use super::*;

/// Ownership's lowering of link's instances (contract 4): where each concrete type copies,
/// binds and drops. It says nothing: every body passed [`crate::check`] before link.
pub fn lower(d: &dyn Cx, p: &mut Program) -> Owned {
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
    let owned = run(d, p, &rows);
    if p.errors.is_empty() {
        crate::pointers::keep(p, &owned.binds);
    }
    crate::place_copies(p, &owned.copies);
    let raw = instances(&p.insts, Stage::Raw, p.globals.len());
    p.errors.extend(raw);
    owned
}

fn run(d: &dyn Cx, p: &Program, globals: &[cpl_next_ir::ir::GlobalRow]) -> Owned {
    let mut w = walker(d, p as &dyn Shape<CTy>, globals);
    let order = w.order();
    w.settle(&order);
    w.report = true;
    // Legality is each item's, said once at its definition (`check`); an instance only
    // settles what its lowering needs: copies, binds and hidden copies.
    for &i in &order {
        w.instance(i);
    }
    Owned {
        copies: w.copies,
        binds: w.binds,
        hidden_generic_copies: w.hidden,
    }
}
