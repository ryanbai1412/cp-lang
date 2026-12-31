//! A steered generator's items (`Hands::Steered`, R06.3.4): each `yield` hands the loop a place
//! of the generator's own (`LendOut`), which the loop may write but not move for one turn, and
//! which the generator reads after the loop's turn as the loop left it.

use cpl_ir::ir::{Expr, Hands, Place, Stmt, EK};
use cpl_ir::prog::{CTy, Program};

/// Makes every `yield` of a steered instance a `LendOut` of a local the instance owns: a local
/// yielded whole is handed itself, any other item is set in a fresh local first.
pub(crate) fn hand_places(p: &mut Program) {
    for f in &mut p.insts {
        if !matches!(f.region, Some((Hands::Steered, _))) {
            continue;
        }
        let kept: Vec<bool> = (0..f.locals.len())
            .map(|l| f.is_lent(l) || f.params.iter().any(|&(x, _)| x == l))
            .collect();
        block(&mut f.body, &mut f.locals, &kept);
    }
}

fn block(b: &mut Vec<Stmt<CTy>>, locals: &mut Vec<CTy>, kept: &[bool]) {
    for mut st in std::mem::take(b) {
        if let Stmt::If(_, x, y) | Stmt::Loop(x, y, _) = &mut st {
            block(x, locals, kept);
            block(y, locals, kept);
        }
        if let Stmt::Switch(_, arms) = &mut st {
            arms.iter_mut().for_each(|a| block(a, locals, kept));
        }
        if let Stmt::Region { body, .. } = &mut st {
            block(body, locals, kept);
        }
        let Stmt::Yield(e) = st else {
            b.push(st);
            continue;
        };
        let whole = if let EK::Copy(Place::Local(l)) = e.kind {
            Some(l)
        } else {
            None
        };
        let l = match whole.filter(|&l| own(l, &e, locals, kept)) {
            Some(l) => l,
            None => {
                let t = locals.len();
                locals.push(e.ty.clone());
                b.push(Stmt::Let(t, e));
                t
            }
        };
        b.push(Stmt::LendOut(Place::Local(l)));
    }
}

/// Whether local `l`, yielded whole as `e`, is the instance's own to hand: not a param or a
/// lent value, and of the item's type.
fn own(l: usize, e: &Expr<CTy>, locals: &[CTy], kept: &[bool]) -> bool {
    !kept.get(l).copied().unwrap_or(true)
        && locals.get(l) == Some(&e.ty)
        && !matches!(e.ty, CTy::Lent(_) | CTy::Ref(_))
}
