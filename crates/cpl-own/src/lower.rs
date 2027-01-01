//! `own::lower`: makes each linked instance's pointer slots, views, moves and drops explicit
//! (contract 4). Legality was decided before link (`own::check`), so this never rejects: it
//! takes a linked, verified program and returns nothing but the program it rewrote.

use super::*;

/// What lowering reads of a program's types: a value's parts and a closure's captures.
pub trait Types {
    /// A struct's fields, then a sum's payloads (`Program::parts`).
    fn parts(&self, t: &CTy) -> Vec<CTy>;
    /// The types of what closure `k` captures; `None` for one with no instance.
    fn captures(&self, k: &InstKey) -> Option<Vec<CTy>>;
}

/// R1: whether a value of type `ty` is plain (`cpl_ir::prog::plain`).
pub(crate) fn plain(t: &dyn Types, ty: &CTy) -> bool {
    cpl_ir::prog::plain(&|s| t.parts(s), &|k| t.captures(k), ty)
}

/// What lowering an instance reads of an instance it calls: each is read from that
/// instance's linked body alone, except `lends`, which recurses through its callees.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Callee {
    /// It returns a value lent from its read params ([`lends`]).
    pub lends: bool,
    /// Each param's mode, whether the callee views it ([`views`]), and its type.
    pub params: Vec<(Mode, bool, CTy)>,
    /// How it hands its items, when it is a generator or lender.
    pub hands: Option<Hands>,
}

impl Callee {
    /// What `f`, a linked instance, tells the instances that call it, given whether it lends.
    pub fn of(f: &Func<CTy>, t: &dyn Types, lends: bool) -> Callee {
        let params = (f.params.iter().zip(views(f, t)))
            .map(|(&(l, m), v)| (m, v, f.locals[l].clone()))
            .collect();
        Callee {
            lends,
            params,
            hands: f.region.as_ref().map(|(h, _)| *h),
        }
    }
}

/// Whether linked instance `f` returns a value lent from its read params, given which of its
/// callees do: one step of a least fixpoint from `false`, since a callee can return another's
/// result; the answers only grow as the callees' do.
pub fn lends(f: &Func<CTy>, t: &dyn Types, callee: &dyn Fn(usize) -> bool) -> bool {
    crate::pointers::returns_lent(f, t, callee)
}

/// Lowers every instance of `p`, which link made and the verifier passed, each through
/// [`lower_one`] from what its callees' linked bodies say.
pub fn lower(p: &mut Program) {
    let mut insts = std::mem::take(&mut p.insts);
    let t = Shapes {
        structs: &p.structs,
        sums: &p.sums,
        caps: (p.index.iter())
            .filter_map(|(k, &i)| Some((k.clone(), captures(insts.get(i)?))))
            .collect(),
    };
    let mut lending = vec![false; insts.len()];
    loop {
        let next: Vec<bool> = (insts.iter().enumerate())
            .map(|(i, f)| lending[i] || lends(f, &t, &|j| lending.get(j) == Some(&true)))
            .collect();
        if next == lending {
            break;
        }
        lending = next;
    }
    let callees: Vec<Callee> = (insts.iter().zip(&lending))
        .map(|(f, &l)| Callee::of(f, &t, l))
        .collect();
    let callee = |j: usize| callees.get(j).cloned().unwrap_or_default();
    for (f, &l) in insts.iter_mut().zip(&lending) {
        lower_one(f, &t, &|g| p.global_rows[g].fixed(), l, &callee);
    }
    p.insts = insts;
}

/// The types of what closure instance `f` captures.
fn captures(f: &Func<CTy>) -> Vec<CTy> {
    (f.params[..f.n_captures].iter())
        .map(|(l, _)| f.locals[*l].clone())
        .collect()
}

/// A linked program's types, its closures' captures read before lowering (which keeps them).
struct Shapes<'a> {
    structs: &'a BTreeMap<CTy, Vec<CTy>>,
    sums: &'a BTreeMap<CTy, Vec<CTy>>,
    caps: BTreeMap<InstKey, Vec<CTy>>,
}
impl Types for Shapes<'_> {
    fn parts(&self, t: &CTy) -> Vec<CTy> {
        cpl_ir::prog::parts(self.structs, self.sums, t)
    }
    fn captures(&self, k: &InstKey) -> Option<Vec<CTy>> {
        self.caps.get(k).cloned()
    }
}

/// Lowers one linked instance `f` (contract 4), reading global stability
/// (`GlobalRow::fixed`) in its own numbering and other instances only through
/// `callee`, by the index its body's `Target::Inst` names: makes its pointer slots explicit
/// (`lends` says whether it returns lent), settles each place passed to a call (`EK::Pass`) as
/// a view from the call's start (R11) or a read (a call that also writes the place was
/// rejected before link, decision 783), marks the params it reads in place (`Func::views`)
/// and its lent locals, places every release (`Func::drops`, `Stmt::Drop`) and marks moves.
pub fn lower_one(
    f: &mut Func<CTy>,
    t: &dyn Types,
    fixed_global: &dyn Fn(usize) -> bool,
    lends: bool,
    callee: &dyn Fn(usize) -> Callee,
) {
    crate::pointers::keep(f, t, lends, &|j| callee(j).lends);
    Settle {
        suspends: f.region.is_some(),
        fixed_global,
        locals: &mut f.locals,
    }
    .block(&mut f.body);
    crate::steer::hand_places(f);
    f.views = views(f, t);
    crate::lent::mark(f, &|j| callee(j).hands);
    move_exchange(f, t);
    let params = |j: usize| -> Vec<(bool, CTy)> {
        (callee(j).params.into_iter())
            .map(|(_, v, ty)| (v, ty))
            .collect()
    };
    drops::place(f, t, &params);
    // A `var` param is a lend and a viewed one is read where the caller has it, so an
    // argument passed to either is never moved.
    let kept = |j: usize| -> Vec<bool> {
        (callee(j).params.iter())
            .map(|&(m, v, _)| m.lent() || v)
            .collect()
    };
    mark_moves(f, t, &kept);
}

/// A `mut` param normally stays the caller's even at its last read. In
/// `(a, b) = (b, a)` both places are refilled before the caller sees them.
/// Match the whole body before drop placement: no projection, intervening
/// call or early exit can observe a vacant slot or keep a saved value.
fn move_exchange(f: &mut Func<CTy>, t: &dyn Types) {
    // Specialization leaves the selected branch under a literal condition.
    // It still accounts for the entire executed body.
    let body = match f.body.as_mut_slice() {
        [Stmt::If(test, yes, no)] => {
            let EK::Bool(take_yes) = test.kind else {
                return;
            };
            if take_yes {
                yes.as_mut_slice()
            } else {
                no.as_mut_slice()
            }
        }
        body => body,
    };
    let [Stmt::Let(x, save_b), Stmt::Let(y, save_a), put_a, put_b] = body else {
        return;
    };
    let (Stmt::Assign(Place::Local(a), from_x), Stmt::Assign(Place::Local(b), from_y)) =
        (put_a, put_b)
    else {
        return;
    };
    let temp = |l: usize| !f.lent[l] && !f.params.iter().any(|&(p, _)| p == l);
    let slot = |l: usize| !f.lent[l] && f.params.contains(&(l, Mode::Mut));
    if x == y || !temp(*x) || !temp(*y) || a == b || !slot(*a) || !slot(*b) {
        return;
    }
    let read = |l| EK::Copy(Place::Local(l));
    if save_b.kind != read(*b)
        || save_a.kind != read(*a)
        || from_x.kind != read(*x)
        || from_y.kind != read(*y)
        || plain(t, &save_a.ty)
    {
        return;
    }
    save_a.kind = EK::Move(Place::Local(*a));
    save_b.kind = EK::Move(Place::Local(*b));
    // Take a first and restore its value last. Even a broken disjointness
    // promise passing the same slot twice then leaves it intact (R05.1.1).
    body.swap(0, 1);
}

/// The last read of an owned local's heap value moves it (R05.5.3): `EK::Move`. A local whose
/// address a closure or a lent slot holds, a param the caller keeps (`kept`, per callee), or a
/// lent item is only ever copied.
fn mark_moves(f: &mut Func<CTy>, t: &dyn Types, kept: &dyn Fn(usize) -> Vec<bool>) {
    let movable: Vec<bool> = (0..f.locals.len())
        .map(|l| {
            let held = (f.params.iter()).any(|&(x, m)| x == l && m.lent());
            let ty = &f.locals[l];
            !held
                && !f.is_lent(l)
                && !plain(t, ty)
                && !matches!(ty, CTy::Ref(_))
                && !cpl_ir::ir::addressed(&f.body, l)
        })
        .collect();
    let mut last = Last::new(&f.body);
    let owns_items = matches!(f.region, Some((Hands::Owned, _)));
    moves_in(&mut f.body, &mut last, &movable, kept, owns_items);
}
/// Marks the moves in `b`, its statements stepped through in `Last`'s order.
fn moves_in(
    b: &mut [Stmt<CTy>],
    last: &mut Last,
    movable: &[bool],
    kept: &dyn Fn(usize) -> Vec<bool>,
    owns_items: bool,
) {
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
            // Only a by-value handoff transfers the item to the consumer.
            Stmt::Yield(e) if owns_items => moves_expr(e, &lasts, kept),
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
                moves_in(x, last, movable, kept, owns_items);
                moves_in(y, last, movable, kept, owns_items);
            }
            Stmt::Switch(_, arms) => arms
                .iter_mut()
                .for_each(|a| moves_in(a, last, movable, kept, owns_items)),
            Stmt::Region { body, .. } => moves_in(body, last, movable, kept, owns_items),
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
fn moves_expr(e: &mut Expr<CTy>, lasts: &[usize], kept: &dyn Fn(usize) -> Vec<bool>) {
    match &mut e.kind {
        EK::WalkBuild { gen, .. } => match *gen {},
        EK::Copy(Place::Local(l)) if lasts.contains(l) => e.kind = EK::Move(Place::Local(*l)),
        EK::MakeStruct(xs) | EK::MakeClosure(xs) => {
            xs.iter_mut().for_each(|x| moves_expr(x, lasts, kept))
        }
        EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => moves_expr(x, lasts, kept),
        EK::Call(t, xs, _) => {
            let keeps = if let Target::Inst(f) = t {
                kept(*f)
            } else {
                Vec::new()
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
pub fn views(f: &Func<CTy>, t: &dyn Types) -> Vec<bool> {
    (f.params.iter())
        .map(|(l, m)| *m == Mode::Read && !sets(&f.body, *l) && !plain(t, &f.locals[*l]))
        .collect()
}
/// A passed place is viewed where it can be and read in place otherwise: no call copies one
/// in (R4, decision 783).
struct Settle<'a> {
    suspends: bool,
    fixed_global: &'a dyn Fn(usize) -> bool,
    locals: &'a mut Vec<CTy>,
}
impl Settle<'_> {
    /// A caller can replace a global while the generator is suspended.
    /// A projection can also depend on a changing index or dereference.
    fn stable(&self, p: &Place<CTy>) -> bool {
        p.local().is_some() || matches!(p, Place::Global(g) if (self.fixed_global)(*g))
    }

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
            Stmt::Region {
                args, body, lend, ..
            } => {
                // Walk the entry value when yielding can invalidate a view.
                if self.suspends && !*lend {
                    for arg in &mut *args {
                        let Arg::Value(v) = arg else { continue };
                        let EK::Pass(p, true, _) = &v.kind else {
                            continue;
                        };
                        if !self.stable(p) {
                            let local = self.locals.len();
                            self.locals.push(v.ty.clone());
                            v.kind = EK::Copy(p.clone());
                            pre.push(Stmt::Let(local, v.clone()));
                            *arg = Arg::View(Place::Local(local));
                        }
                    }
                }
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
