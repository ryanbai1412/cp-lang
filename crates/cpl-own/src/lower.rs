//! `own::lower`: makes each linked instance's pointer slots, moves and drops explicit
//! (contract 4). Legality was decided before link (`own::check`), so this never rejects.

use cpl_ir::prog::Program;

/// Lowers the instances link made, where it made them all.
pub fn lower(p: &mut Program) {
    use cpl_ir::verify::{all, callees, instances, Stage};
    // A program link rejected can be partial (it stops at an instantiation that does not
    // end), so there is nothing sound to lower; link's error is the answer.
    if !p.errors.is_empty() {
        return;
    }
    let fast = callees(&p.insts);
    p.errors
        .extend(all(&p.insts, Stage::Instances, &fast, p.globals.len()));
    if p.errors.is_empty() {
        crate::pointers::keep(p);
    }
    crate::settle(p);
    let raw = instances(&p.insts, Stage::Raw, p.globals.len());
    p.errors.extend(raw);
}
