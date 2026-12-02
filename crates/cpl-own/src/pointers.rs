//! Ownership's lent verdicts, carried into the instances' types (contract 4). A value read
//! through a lent slot under a parameter is the caller's place (R05.5.3): where ownership
//! holds a binding as a view of a parameter, the binding is a pointer to that place, not a
//! copy of it, so a view cut from it stays valid after the call returns.
use cpl_ir::ir::{Arg, Expr, Place, Stmt, Target, EK};
use cpl_ir::prog::{CTy, Program};
use std::collections::BTreeSet;

/// Turns each instance whose result is always read through a lent slot under a parameter
/// into one that returns the pointer, and each binding that views only the parameters,
/// set once from such a read, into a pointer read through.
pub(crate) fn keep(p: &mut Program) {
    let lending: BTreeSet<usize> = (0..p.insts.len()).filter(|&i| returns_lent(p, i)).collect();
    for &i in &lending {
        let f = &mut p.insts[i];
        f.ret = CTy::Lent(Box::new(f.ret.clone()));
        let ret = f.ret.clone();
        each_return(&mut f.body, &mut |e| {
            if let EK::Copy(q) = &e.kind {
                e.kind = EK::Lent(q.clone());
                e.ty = ret.clone();
            }
        });
    }
    for i in 0..p.insts.len() {
        let views = views(p, i, &lending);
        let f = &mut p.insts[i];
        for &l in &views {
            f.locals[l] = CTy::Lent(Box::new(f.locals[l].clone()));
        }
        let body = std::mem::take(&mut f.body);
        let mut at = At {
            locals: &mut f.locals,
            lending: &lending,
            views: &views,
        };
        f.body = at.block(body);
    }
}

/// The root local of `q` when it reads through a lent slot of a field under a parameter.
fn through_param(q: &Place, params: &[usize]) -> bool {
    matches!(q, Place::Through(b) if matches!(**b, Place::Field(..)))
        && q.local().is_some_and(|l| params.contains(&l))
}

fn params(p: &Program, i: usize) -> Vec<usize> {
    let f = &p.insts[i];
    f.params[f.n_captures..].iter().map(|(l, _)| *l).collect()
}

fn returns_lent(p: &Program, i: usize) -> bool {
    let f = &p.insts[i];
    if p.plain(&f.ret) || matches!(f.ret, CTy::Lent(_)) {
        return false;
    }
    let params = params(p, i);
    let (mut all, mut any) = (true, false);
    let mut body = f.body.clone();
    each_return(&mut body, &mut |e| {
        any = true;
        all &= matches!(&e.kind, EK::Copy(q) if through_param(q, &params));
    });
    any && all
}

fn each_return(b: &mut [Stmt<CTy>], f: &mut impl FnMut(&mut Expr<CTy>)) {
    for s in b {
        match s {
            Stmt::Return(Some(e)) => f(e),
            Stmt::If(_, x, y) | Stmt::Loop(x, y, _) => {
                each_return(x, f);
                each_return(y, f);
            }
            Stmt::Switch(_, arms) => arms.iter_mut().for_each(|a| each_return(a, f)),
            Stmt::Region { body, .. } => each_return(body, f),
            _ => {}
        }
    }
}

/// The locals of instance `i` that become pointers: set once, from a read through a lent
/// slot under a parameter or from a call that returns one, never written or lent after,
/// and built only from the parameters' places (or plain values).
fn views(p: &Program, i: usize, lending: &BTreeSet<usize>) -> BTreeSet<usize> {
    let f = &p.insts[i];
    let params = params(p, i);
    let mut lets: Vec<(usize, bool)> = Vec::new();
    let mut shaped: BTreeSet<usize> = BTreeSet::new();
    let mut touched = BTreeSet::new();
    let from = |xs: &[Arg<CTy>]| {
        let place = |a: &Arg<CTy>| match a {
            Arg::Lend(q) | Arg::View(q) => Some(q.clone()),
            Arg::Value(Expr {
                kind: EK::Copy(q) | EK::Pass(q, ..),
                ..
            }) => Some(q.clone()),
            Arg::Value(_) => None,
        };
        let roots: Vec<Option<usize>> = xs.iter().filter_map(place).map(|q| q.local()).collect();
        let param = |r: &Option<usize>| r.is_some_and(|r| params.contains(&r));
        let fine = |r: &Option<usize>| param(r) || r.is_some_and(|r| p.plain(&f.locals[r]));
        roots.iter().any(param) && roots.iter().all(fine)
    };
    scan(&f.body, &mut |s| match s {
        Stmt::Let(l, e) => {
            let lent = match &e.kind {
                EK::Copy(q) => through_param(q, &params),
                EK::Call(Target::Inst(j), ..) => lending.contains(j),
                _ => false,
            };
            // What the binding can lend: a read through a parameter, or a call's result,
            // which lends only what the call was given (R8).
            let from_params =
                matches!(&e.kind, EK::Copy(_)) || matches!(&e.kind, EK::Call(_, xs, _) if from(xs));
            if from_params {
                shaped.insert(*l);
            }
            lets.push((*l, lent));
        }
        Stmt::Assign(q, _) | Stmt::LendOut(q) => touched.extend(q.local()),
        Stmt::Region { var, .. } => {
            touched.insert(*var);
        }
        _ => {}
    });
    scan_exprs(&f.body, &mut |e| match &e.kind {
        EK::AddrOf(q) | EK::Lent(q) => touched.extend(q.local()),
        EK::Intr(_, xs, _) | EK::Call(_, xs, _) | EK::CallValue(_, xs, _) => {
            for a in xs {
                if let Arg::Lend(q) = a {
                    touched.extend(q.local());
                }
            }
        }
        _ => {}
    });
    let mut out = BTreeSet::new();
    for &(l, lent) in &lets {
        let once = lets.iter().filter(|(x, _)| *x == l).count() == 1;
        let t = &f.locals[l];
        if lent
            && once
            && !touched.contains(&l)
            && !p.plain(t)
            && !matches!(t, CTy::Lent(_))
            && shaped.contains(&l)
        {
            out.insert(l);
        }
    }
    out
}

fn scan(b: &[Stmt<CTy>], f: &mut impl FnMut(&Stmt<CTy>)) {
    for s in b {
        f(s);
        match s {
            Stmt::If(_, x, y) | Stmt::Loop(x, y, _) => {
                scan(x, f);
                scan(y, f);
            }
            Stmt::Switch(_, arms) => arms.iter().for_each(|a| scan(a, f)),
            Stmt::Region { body, .. } => scan(body, f),
            _ => {}
        }
    }
}

fn scan_exprs(b: &[Stmt<CTy>], f: &mut impl FnMut(&Expr<CTy>)) {
    fn expr(e: &Expr<CTy>, f: &mut impl FnMut(&Expr<CTy>)) {
        f(e);
        match &e.kind {
            EK::MakeStruct(xs) | EK::MakeClosure(xs) => xs.iter().for_each(|x| expr(x, f)),
            EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => expr(x, f),
            EK::Intr(_, xs, _) | EK::Call(_, xs, _) => args(xs, f),
            EK::CallValue(g, xs, _) => {
                expr(g, f);
                args(xs, f);
            }
            _ => {}
        }
    }
    fn args(xs: &[Arg<CTy>], f: &mut impl FnMut(&Expr<CTy>)) {
        for a in xs {
            if let Arg::Value(v) = a {
                expr(v, f);
            }
        }
    }
    scan(b, &mut |s| match s {
        Stmt::Let(_, e)
        | Stmt::Assign(_, e)
        | Stmt::Expr(e)
        | Stmt::Yield(e)
        | Stmt::Fact(e)
        | Stmt::Return(Some(e))
        | Stmt::If(e, ..)
        | Stmt::Switch(e, _)
        | Stmt::Check { cond: e, .. } => expr(e, f),
        Stmt::Region { args: xs, .. } => args(xs, f),
        Stmt::Event(ev) => ev.vals.iter().for_each(|x| expr(x, f)),
        _ => {}
    });
}

/// Rewrites a body: a call returning a pointer is held in a pointer temporary and read
/// through it, unless it sets a binding that is itself a pointer; each read of such a
/// binding goes through it.
struct At<'a> {
    locals: &'a mut Vec<CTy>,
    lending: &'a BTreeSet<usize>,
    views: &'a BTreeSet<usize>,
}
impl At<'_> {
    fn block(&mut self, b: Vec<Stmt<CTy>>) -> Vec<Stmt<CTy>> {
        let mut out = Vec::new();
        for s in b {
            let mut pre = Vec::new();
            let s = self.stmt(s, &mut pre);
            out.extend(pre);
            out.push(s);
        }
        out
    }
    fn stmt(&mut self, mut s: Stmt<CTy>, pre: &mut Vec<Stmt<CTy>>) -> Stmt<CTy> {
        match &mut s {
            Stmt::Let(l, e) if self.views.contains(l) => {
                match &e.kind {
                    EK::Copy(q) => e.kind = EK::Lent(q.clone()),
                    _ => self.args_of(e, pre),
                }
                e.ty = self.locals[*l].clone();
            }
            Stmt::Expr(e) if self.calls_lending(e) => {
                self.args_of(e, pre);
                e.ty = CTy::Lent(Box::new(e.ty.clone()));
            }
            Stmt::Let(_, e)
            | Stmt::Expr(e)
            | Stmt::Yield(e)
            | Stmt::Fact(e)
            | Stmt::Return(Some(e))
            | Stmt::Check { cond: e, .. } => self.expr(e, pre),
            Stmt::Assign(q, e) => {
                self.expr(e, pre);
                self.place(q);
            }
            Stmt::If(c, x, y) => {
                self.expr(c, pre);
                *x = self.block(std::mem::take(x));
                *y = self.block(std::mem::take(y));
            }
            Stmt::Loop(x, y, _) => {
                *x = self.block(std::mem::take(x));
                *y = self.block(std::mem::take(y));
            }
            Stmt::Switch(c, arms) => {
                self.expr(c, pre);
                for a in arms.iter_mut() {
                    *a = self.block(std::mem::take(a));
                }
            }
            Stmt::Region { args, body, .. } => {
                self.args(args, pre);
                *body = self.block(std::mem::take(body));
            }
            Stmt::Event(ev) => ev.vals.iter_mut().for_each(|x| self.expr(x, pre)),
            Stmt::LendOut(q) => self.place(q),
            Stmt::Drop(_) | Stmt::Return(None) | Stmt::Break | Stmt::Continue => {}
        }
        s
    }
    fn calls_lending(&self, e: &Expr<CTy>) -> bool {
        matches!(&e.kind, EK::Call(Target::Inst(j), ..) if self.lending.contains(j))
    }
    fn args_of(&mut self, e: &mut Expr<CTy>, pre: &mut Vec<Stmt<CTy>>) {
        if let EK::Intr(_, xs, _) | EK::Call(_, xs, _) = &mut e.kind {
            self.args(xs, pre);
        }
    }
    fn args(&mut self, xs: &mut [Arg<CTy>], pre: &mut Vec<Stmt<CTy>>) {
        for a in xs {
            match a {
                Arg::Value(v) => self.expr(v, pre),
                Arg::View(q) | Arg::Lend(q) => self.place(q),
            }
        }
    }
    fn expr(&mut self, e: &mut Expr<CTy>, pre: &mut Vec<Stmt<CTy>>) {
        if self.calls_lending(e) {
            let mut call = e.clone();
            self.args_of(&mut call, pre);
            call.ty = CTy::Lent(Box::new(e.ty.clone()));
            let t = self.locals.len();
            self.locals.push(call.ty.clone());
            pre.push(Stmt::Let(t, call));
            e.kind = EK::Copy(Place::Through(Box::new(Place::Local(t))));
            return;
        }
        match &mut e.kind {
            EK::Copy(q) | EK::Pass(q, ..) | EK::AddrOf(q) | EK::Lent(q) | EK::Tag(q) => {
                self.place(q)
            }
            EK::MakeStruct(xs) | EK::MakeClosure(xs) => {
                xs.iter_mut().for_each(|x| self.expr(x, pre))
            }
            EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => self.expr(x, pre),
            EK::Intr(_, xs, _) | EK::Call(_, xs, _) => self.args(xs, pre),
            EK::CallValue(g, xs, _) => {
                self.expr(g, pre);
                self.args(xs, pre);
            }
            _ => {}
        }
    }
    /// A place rooted at a pointer binding reads through it.
    fn place(&self, q: &mut Place) {
        let root = q.root_mut();
        if let Place::Local(l) = root {
            if self.views.contains(l) {
                *root = Place::Through(Box::new(Place::Local(*l)));
            }
        }
    }
}
