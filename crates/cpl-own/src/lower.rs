//! `own::lower`: makes each linked instance's pointer slots, views, moves and drops explicit
//! (contract 4). Legality was decided before link (`own::check`), so this never rejects: it
//! takes a linked, verified program and returns nothing but the program it rewrote.

use super::*;

/// Lowers every instance of `p`, which link made and the verifier passed.
pub fn lower(p: &mut Program) {
    crate::pointers::keep(p);
    settle(p);
}

/// Settles each place passed to a call (`EK::Pass`) in the linked program: a view from the
/// call's start (R11) or a read; a call that also writes the place was rejected before link
/// (decision 783). Then marks the params each instance reads in place (`Func::views`), and
/// places every release (`Func::drops`, `Stmt::Drop`).
fn settle(p: &mut Program) {
    for f in &mut p.insts {
        Settle.block(&mut f.body);
    }
    crate::steer::hand_places(p);
    let views: Vec<Vec<bool>> = p.insts.iter().map(|f| views(p, f)).collect();
    for (f, v) in p.insts.iter_mut().zip(views) {
        f.views = v;
    }
    crate::lent::mark(p);
    drops::place(p);
    mark_moves(p);
}

/// The last read of an owned local's heap value moves it (R05.5.3): `EK::Move`. A local whose
/// address a closure or a lent slot holds, a param the caller keeps, or a lent item is only
/// ever copied.
fn mark_moves(p: &mut Program) {
    // Per fn, its params the caller keeps: a `var` param is a lend and a viewed one is read
    // where the caller has it, so an argument passed to either is never moved.
    let kept: Vec<Vec<bool>> = (p.insts.iter())
        .map(|f| {
            (f.params.iter().zip(&f.views))
                .map(|(&(_, m), &v)| m.lent() || v)
                .collect()
        })
        .collect();
    let mut insts = std::mem::take(&mut p.insts);
    for f in &mut insts {
        let movable: Vec<bool> = (0..f.locals.len())
            .map(|l| {
                let kept = (f.params.iter()).any(|&(x, m)| x == l && m.lent());
                let t = &f.locals[l];
                !kept
                    && !f.is_lent(l)
                    && !p.plain(t)
                    && !matches!(t, CTy::Ref(_))
                    && !cpl_ir::ir::addressed(&f.body, l)
            })
            .collect();
        let mut last = Last::new(&f.body);
        moves_in(&mut f.body, &mut last, &movable, &kept);
    }
    p.insts = insts;
}
/// Marks the moves in `b`, its statements stepped through in `Last`'s order.
fn moves_in(b: &mut [Stmt<CTy>], last: &mut Last, movable: &[bool], kept: &[Vec<bool>]) {
    for s in b {
        last.stmt(s);
        let lasts: Vec<usize> = (last.here.iter())
            .copied()
            .filter(|&l| movable[l])
            .collect();
        match s {
            Stmt::Walk { gen, .. } => match *gen {},
            Stmt::Let(_, e) | Stmt::Assign(_, e) | Stmt::Expr(e) | Stmt::Return(Some(e)) => {
                moves_expr(e, &lasts, kept)
            }
            Stmt::If(..)
            | Stmt::Loop(..)
            | Stmt::Switch(..)
            | Stmt::Return(None)
            | Stmt::Check { .. }
            | Stmt::Region { .. }
            | Stmt::Yield(_)
            | Stmt::Fact(_)
            | Stmt::LendOut(_)
            | Stmt::Drop(_)
            | Stmt::Event(_)
            | Stmt::Break
            | Stmt::Continue => {}
        }
        match s {
            Stmt::Walk { gen, .. } => match *gen {},
            Stmt::If(_, x, y) | Stmt::Loop(x, y, _) => {
                moves_in(x, last, movable, kept);
                moves_in(y, last, movable, kept);
            }
            Stmt::Switch(_, arms) => arms
                .iter_mut()
                .for_each(|a| moves_in(a, last, movable, kept)),
            Stmt::Region { body, .. } => moves_in(body, last, movable, kept),
            Stmt::Let(..)
            | Stmt::Assign(..)
            | Stmt::Expr(_)
            | Stmt::Return(_)
            | Stmt::Check { .. }
            | Stmt::Yield(_)
            | Stmt::Fact(_)
            | Stmt::LendOut(_)
            | Stmt::Drop(_)
            | Stmt::Event(_)
            | Stmt::Break
            | Stmt::Continue => {}
        }
    }
}
fn moves_expr(e: &mut Expr<CTy>, lasts: &[usize], kept: &[Vec<bool>]) {
    match &mut e.kind {
        EK::WalkBuild { gen, .. } => match *gen {},
        EK::Copy(Place::Local(l)) if lasts.contains(l) => e.kind = EK::Move(Place::Local(*l)),
        EK::MakeStruct(xs) | EK::MakeClosure(xs) => {
            xs.iter_mut().for_each(|x| moves_expr(x, lasts, kept))
        }
        EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => moves_expr(x, lasts, kept),
        EK::Call(t, xs, _) => {
            let keeps = if let Target::Inst(f) = t {
                kept.get(*f).map_or(&[][..], |k| k.as_slice())
            } else {
                &[]
            };
            for (k, a) in xs.iter_mut().enumerate() {
                if let Arg::Value(v) = a {
                    if !keeps.get(k).copied().unwrap_or(false) {
                        moves_expr(v, lasts, kept);
                    }
                }
            }
        }
        // A fn value called is read where it is (`canonicalize`), so only its args move.
        EK::Intr(_, xs, _) | EK::CallValue(_, xs, _) => {
            for a in xs {
                if let Arg::Value(v) = a {
                    moves_expr(v, lasts, kept);
                }
            }
        }
        EK::Int(_)
        | EK::TypeValue(_)
        | EK::F64(_)
        | EK::Bool(_)
        | EK::Kept(..)
        | EK::Unit
        | EK::Copy(_)
        | EK::Move(_)
        | EK::Pass(..)
        | EK::AddrOf(_)
        | EK::Lent(_)
        | EK::Text(_)
        | EK::Tag(_)
        | EK::DomLen(_)
        | EK::DomLo(_)
        | EK::DomHeld(_)
        | EK::DomCounted(_)
        | EK::HasBound(..) => {}
    }
}
/// Which params the callee reads where the caller has them: nothing writes one and it has a
/// heap part, so passing it takes no copy (R1).
fn views(p: &Program, f: &Func<CTy>) -> Vec<bool> {
    (f.params.iter())
        .map(|(l, m)| *m == Mode::Read && !sets(&f.body, *l) && !p.plain(&f.locals[*l]))
        .collect()
}
/// A passed place is viewed where it can be and read in place otherwise: no call copies one
/// in (R4, decision 783).
struct Settle;
impl Settle {
    fn block(&mut self, b: &mut Vec<Stmt<CTy>>) {
        for mut st in std::mem::take(b) {
            if let Stmt::Let(_, e) = &mut st {
                if let EK::Pass(p, view, _) = &e.kind {
                    if *view {
                        continue;
                    }
                    e.kind = EK::Copy(p.clone());
                    b.push(st);
                    continue;
                }
            }
            let mut pre = Vec::new();
            self.stmt(&mut st, &mut pre);
            b.extend(pre);
            b.push(st);
        }
    }
    fn stmt(&mut self, st: &mut Stmt<CTy>, pre: &mut Vec<Stmt<CTy>>) {
        match st {
            Stmt::Walk { gen, .. } => match *gen {},
            Stmt::Let(_, e)
            | Stmt::Assign(_, e)
            | Stmt::Expr(e)
            | Stmt::Return(Some(e))
            | Stmt::Yield(e)
            | Stmt::Fact(e)
            | Stmt::Check { cond: e, .. } => self.expr(e, pre),
            Stmt::If(c, a, b) => {
                self.expr(c, pre);
                self.block(a);
                self.block(b);
            }
            Stmt::Loop(a, b, _) => {
                self.block(a);
                self.block(b);
            }
            Stmt::Switch(e, bs) => {
                self.expr(e, pre);
                bs.iter_mut().for_each(|b| self.block(b));
            }
            Stmt::Event(cpl_ir::ir::EventPoint { vals: xs, .. }) => {
                xs.iter_mut().for_each(|x| self.expr(x, pre))
            }
            Stmt::Region { args, body, .. } => {
                self.args(args, pre);
                self.block(body);
            }
            Stmt::Return(None)
            | Stmt::LendOut(_)
            | Stmt::Drop(_)
            | Stmt::Break
            | Stmt::Continue => {}
        }
    }
    fn args(&mut self, xs: &mut [Arg<CTy>], pre: &mut Vec<Stmt<CTy>>) {
        for a in xs {
            let Arg::Value(v) = a else { continue };
            if let EK::Pass(p, true, _) = &v.kind {
                *a = Arg::View(p.clone());
            } else {
                self.expr(v, pre);
            }
        }
    }
    fn expr(&mut self, e: &mut Expr<CTy>, pre: &mut Vec<Stmt<CTy>>) {
        if let EK::Pass(p, _, _) = &e.kind {
            e.kind = EK::Copy(p.clone());
            return;
        }
        match &mut e.kind {
            EK::WalkBuild { gen, .. } => match *gen {},
            EK::MakeStruct(xs) | EK::MakeClosure(xs) => {
                xs.iter_mut().for_each(|x| self.expr(x, pre))
            }
            EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => self.expr(x, pre),
            EK::Intr(_, xs, _) | EK::Call(_, xs, _) => self.args(xs, pre),
            EK::CallValue(c, xs, _) => {
                self.expr(c, pre);
                self.args(xs, pre);
            }
            EK::Int(_)
            | EK::TypeValue(_)
            | EK::F64(_)
            | EK::Bool(_)
            | EK::Kept(..)
            | EK::Unit
            | EK::Copy(_)
            | EK::Move(_)
            | EK::Pass(..)
            | EK::AddrOf(_)
            | EK::Lent(_)
            | EK::Text(_)
            | EK::Tag(_)
            | EK::DomLen(_)
            | EK::DomLo(_)
            | EK::DomHeld(_)
            | EK::DomCounted(_)
            | EK::HasBound(..) => {}
        }
    }
}
