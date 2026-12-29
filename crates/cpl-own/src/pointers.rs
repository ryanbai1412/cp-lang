//! Ownership's lent verdicts, carried into the instances' types (contract 4). A value read
//! through a lent slot under a parameter is the caller's place (R05.5.3): where ownership
//! holds a binding as a view of a parameter, the binding is a pointer to that place, not a
//! copy of it, so a view cut from it stays valid after the call returns.
//!
//! A `lends T` result is its source's value too (R05.3.6): an instance that always returns a
//! cell of a read param's storage returns it lent, and a binding of such a result (`a[p]` in
//! `a[p][j]`) is lent while nothing writes, moves or releases its source.
use cpl_ir::ir::{addressed, visit_places, writes, Arg, Expr, Func, Mode, Place, Stmt, Target, EK};
use cpl_ir::prog::{CTy, Program};
use cpl_ty::intr::Intr;
use std::collections::{BTreeMap, BTreeSet};

/// Turns each instance whose result is always read through a lent slot under a parameter
/// into one that returns the pointer, and each binding that views only the parameters,
/// set once from such a read, into a pointer read through.
pub(crate) fn keep(p: &mut Program) {
    let lending = lending(p);
    for i in 0..p.insts.len() {
        let views: BTreeSet<usize> = views(p, i, &lending).into_keys().collect();
        let f = &mut p.insts[i];
        for &l in &views {
            f.locals[l] = CTy::Lent(Box::new(f.locals[l].clone()));
        }
        if lending.contains(&i) {
            f.ret = CTy::Lent(Box::new(f.ret.clone()));
            let ret = f.ret.clone();
            each_return(&mut f.body, &mut |e| {
                // A pointer binding is handed back as it is; a read through a lent slot, lent.
                if let EK::Copy(q) | EK::Move(q) = &e.kind {
                    let view = matches!(q, Place::Local(l) if views.contains(l));
                    e.kind = if view {
                        EK::Copy(q.clone())
                    } else {
                        EK::Lent(q.clone())
                    };
                }
                e.ty = ret.clone();
            });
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

/// The params of instance `i` it reads where the caller has them.
fn read_params(p: &Program, i: usize) -> BTreeSet<usize> {
    let f = &p.insts[i];
    (f.params[f.n_captures..].iter())
        .filter(|(_, m)| *m == Mode::Read)
        .map(|(l, _)| *l)
        .collect()
}

/// The instances that return a lent value, settled as a fixpoint since one can return
/// another's result.
fn lending(p: &Program) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    loop {
        let next: BTreeSet<usize> = (0..p.insts.len())
            .filter(|&i| out.contains(&i) || returns_lent(p, i, &out))
            .collect();
        if next == out {
            return out;
        }
        out = next;
    }
}

/// Whether every return of instance `i` is lent from its read params: a read through a lent
/// slot under one, a cell of one's storage, a lending call given only them, or a binding
/// of one of those.
fn returns_lent(p: &Program, i: usize, lending: &BTreeSet<usize>) -> bool {
    let f = &p.insts[i];
    if p.plain(&f.ret) || matches!(f.ret, CTy::Lent(_)) {
        return false;
    }
    let params = params(p, i);
    let read = read_params(p, i);
    let mut views: Option<BTreeMap<usize, BTreeSet<usize>>> = None;
    let (mut all, mut any) = (true, false);
    let mut body = f.body.clone();
    each_return(&mut body, &mut |e| {
        any = true;
        all &= if let EK::Copy(Place::Local(l)) | EK::Move(Place::Local(l)) = &e.kind {
            let views = views.get_or_insert_with(|| self::views(p, i, lending));
            views.get(l).is_some_and(|rs| rs.is_subset(&read))
        } else {
            matches!(&e.kind, EK::Copy(q) if through_param(q, &params))
                || lent_from(p, e, lending).is_some_and(|rs| rs.is_subset(&read))
        };
    });
    any && all
}

/// The locals `e` lends from when it is a lent value rather than a made one: a cell of a
/// storage of heap values (`raw_get` or `buf[i]`), or a call of an instance that returns a lent value,
/// which lends only what the call was given (R8). `None` for anything else, and for a lend
/// from a global or from a value that is not a place.
fn lent_from(p: &Program, e: &Expr<CTy>, lending: &BTreeSet<usize>) -> Option<BTreeSet<usize>> {
    let xs = if let EK::Intr(Intr::RawGet, xs, _) = &e.kind {
        (!p.plain(e.ty.unlent())).then(|| &xs[..xs.len().min(1)])?
    } else if let EK::Call(Target::Inst(j), xs, _) = &e.kind {
        lending.contains(j).then_some(&xs[..])?
    } else if let EK::Copy(q @ Place::Slot(..)) = &e.kind {
        // A cell of a storage read where its key was checked first (`buf[i]`).
        let heap = !p.plain(e.ty.unlent());
        return heap
            .then(|| q.local().into_iter().collect())
            .filter(|r: &BTreeSet<_>| !r.is_empty());
    } else {
        return None;
    };
    let mut roots = BTreeSet::new();
    for a in xs {
        let q = match a {
            Arg::Value(v) if p.plain(&v.ty) => continue,
            Arg::View(q) | Arg::Lend(q) => q,
            Arg::Value(Expr {
                kind: EK::Copy(q) | EK::Move(q) | EK::Pass(q, ..),
                ..
            }) => q,
            Arg::Value(_) => return None,
        };
        roots.insert(q.local()?);
    }
    Some(roots)
}

/// How many places each local roots in `b`, not counting its releases.
fn uses(b: &[Stmt<CTy>]) -> BTreeMap<usize, usize> {
    let mut n: BTreeMap<usize, usize> = BTreeMap::new();
    let mut b = b.to_vec();
    visit_places(&mut b, &mut |q| {
        if let Some(l) = q.local() {
            *n.entry(l).or_default() += 1;
        }
    });
    scan(&b, &mut |s| {
        if let Stmt::Drop(Place::Local(l)) = s {
            n.entry(*l).and_modify(|c| *c -= 1);
        }
    });
    n
}

/// The statements after `v`'s `let` up to its last use, when its `let` and every use of it
/// (`total` of them) are in one block, so that stretch is all the time it is read.
fn window(b: &[Stmt<CTy>], v: usize, total: usize) -> Option<&[Stmt<CTy>]> {
    if let Some(at) = b
        .iter()
        .position(|s| matches!(s, Stmt::Let(l, _) if *l == v))
    {
        let (mut seen, mut end) = (0, at);
        for (k, s) in b.iter().enumerate().skip(at) {
            let n = uses(std::slice::from_ref(s)).get(&v).copied().unwrap_or(0);
            if n > 0 {
                seen += n;
                end = end.max(k);
            }
        }
        return (seen == total).then(|| &b[at + 1..=end]);
    }
    b.iter().find_map(|s| {
        if let Stmt::If(_, x, y) | Stmt::Loop(x, y, _) = s {
            return window(x, v, total).or_else(|| window(y, v, total));
        }
        if let Stmt::Switch(_, arms) = s {
            return arms.iter().find_map(|a| window(a, v, total));
        }
        let Stmt::Region { body, .. } = s else {
            return None;
        };
        window(body, v, total)
    })
}

/// Whether `b` writes local `r`, or reads it whole where ownership may move it.
fn disturbs(b: &[Stmt<CTy>], r: usize) -> bool {
    let mut hit = writes(b, r);
    let whole = |q: &Place| *q == Place::Local(r);
    scan_exprs(b, &mut |e| {
        hit |= matches!(&e.kind, EK::Copy(q) | EK::Move(q) | EK::Pass(q, ..) if whole(q));
    });
    hit
}

/// A binding of a lent value (`lent_from`) whose source stays put while it is read: its
/// sources, through the bindings it reads from, are never addressed and nothing between
/// the binding and its last use writes or moves them.
fn lent_binding(
    f: &Func<CTy>,
    l: usize,
    roots: BTreeSet<usize>,
    out: &BTreeMap<usize, BTreeSet<usize>>,
    total: &BTreeMap<usize, usize>,
) -> Option<BTreeSet<usize>> {
    let mut all = BTreeSet::new();
    for r in roots {
        all.extend(out.get(&r).into_iter().flatten().copied());
        all.insert(r);
    }
    let stretch = window(&f.body, l, total.get(&l).copied().unwrap_or(0))?;
    let fine = |r: &usize| *r != l && !addressed(&f.body, *r) && !disturbs(stretch, *r);
    all.iter().all(fine).then_some(all)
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

/// The locals of instance `i` that become pointers, each with the locals it lends from: set
/// once, never written or lent after, from a read through a lent slot under a parameter or
/// a call that returns one built only from the parameters' places (or plain values), or
/// from any lent value (`lent_binding`).
fn views(p: &Program, i: usize, lending: &BTreeSet<usize>) -> BTreeMap<usize, BTreeSet<usize>> {
    let f = &p.insts[i];
    let params = params(p, i);
    type Lets = Vec<(usize, Option<BTreeSet<usize>>, Option<BTreeSet<usize>>)>;
    let mut lets: Lets = Vec::new();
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
        (roots.iter().any(param) && roots.iter().all(fine)).then(|| {
            roots
                .into_iter()
                .flatten()
                .filter(|r| params.contains(r))
                .collect()
        })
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
            let from_params = if let EK::Copy(q) = &e.kind {
                Some(q.local().into_iter().collect())
            } else if let EK::Call(_, xs, _) = &e.kind {
                from(xs)
            } else {
                None
            };
            let kept = from_params.filter(|_| lent);
            lets.push((*l, kept, lent_from(p, e, lending)));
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
    let total = uses(&f.body);
    let mut out = BTreeMap::new();
    for (l, kept, lent) in lets.iter().cloned() {
        let once = lets.iter().filter(|(x, ..)| *x == l).count() == 1;
        let t = &f.locals[l];
        if !once || touched.contains(&l) || p.plain(t) || matches!(t, CTy::Lent(_)) {
            continue;
        }
        if let Some(roots) = kept.or_else(|| lent_binding(f, l, lent?, &out, &total)) {
            out.insert(l, roots);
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
            Stmt::Walk { gen, .. } => match *gen {},
            Stmt::Let(l, e) if self.views.contains(l) => {
                match &e.kind {
                    EK::Copy(q) => e.kind = EK::Lent(q.clone()),
                    _ => self.args_of(e, pre),
                }
                e.ty = self.locals[*l].clone();
            }
            // A return a lending instance hands back lent was settled by `keep`.
            Stmt::Return(Some(e)) if matches!(e.ty, CTy::Lent(_)) => {
                if let EK::Lent(q) = &mut e.kind {
                    self.place(q);
                } else if !matches!(e.kind, EK::Copy(Place::Local(_))) {
                    self.args_of(e, pre);
                }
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
            && !matches!(e.ty, CTy::Lent(_))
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
            // A pointer binding is its source's: taking it whole copies it.
            EK::Move(q) if q.local().is_some_and(|l| self.views.contains(&l)) => {
                let q = q.clone();
                e.kind = EK::Copy(q);
                self.expr(e, pre);
            }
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
