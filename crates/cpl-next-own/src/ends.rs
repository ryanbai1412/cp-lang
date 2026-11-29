//! A `let p = mut a[i]` lend lives to `p`'s last use, not to the end of its block (R05.7.7):
//! the statements after it leave the lender's region, so they run once the cell is given back.

use cpl_next_ir::ir::{writes, Stmt};
use cpl_next_ir::prog::{CTy, Program};
use std::collections::BTreeSet;

/// Ends each lend region of `p`'s instances after the last statement that can reach its cell.
pub(crate) fn end_lends(p: &mut Program) {
    for i in 0..p.insts.len() {
        let mut body = std::mem::take(&mut p.insts[i].body);
        split(p, &p.insts[i].locals, &mut body);
        p.insts[i].body = body;
    }
}

fn split(p: &Program, locals: &[CTy], b: &mut Vec<Stmt<CTy>>) {
    let mut out = Vec::with_capacity(b.len());
    for mut s in std::mem::take(b) {
        let mut after = Vec::new();
        match &mut s {
            Stmt::If(_, t, e) => [t, e].into_iter().for_each(|b| split(p, locals, b)),
            Stmt::Loop(body, step, _) => [body, step].into_iter().for_each(|b| split(p, locals, b)),
            Stmt::Switch(_, arms) => arms.iter_mut().for_each(|b| split(p, locals, b)),
            Stmt::Region {
                var, lend, body, ..
            } => {
                split(p, locals, body);
                if *lend {
                    after = body.split_off(held(p, locals, *var, body));
                }
            }
            _ => {}
        }
        out.push(s);
        out.extend(after);
    }
    *b = out;
}

/// How many of `body`'s statements run while cell `var` is lent: through the last naming it or
/// a local that may hold some of it: one not plain that a statement naming one of those writes.
fn held(p: &Program, locals: &[CTy], var: usize, body: &[Stmt<CTy>]) -> usize {
    let mut names = BTreeSet::from([var]);
    loop {
        let upto = (body.iter())
            .rposition(|s| named(s).iter().any(|l| names.contains(l)))
            .map_or(0, |k| k + 1);
        let before = names.len();
        for s in &body[..upto] {
            let ls = named(s);
            if ls.iter().any(|l| names.contains(l)) {
                let holds =
                    |l: &usize| !p.plain(&locals[*l]) && writes(std::slice::from_ref(s), *l);
                names.extend(ls.into_iter().filter(holds));
            }
        }
        if names.len() == before {
            return upto;
        }
    }
}

fn named(s: &Stmt<CTy>) -> BTreeSet<usize> {
    let mut ls = BTreeSet::new();
    cpl_next_ir::ir::visit_places(&mut [s.clone()], &mut |p| ls.extend(p.local()));
    ls
}
