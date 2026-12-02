//! Ownership on link's instances: what each reads, writes and holds, and which passed places are copies.
//! Each instance is walked once its callees are summarized: what it reads, writes and holds
//! of its parameters and of globals (`Fx`), and which parameters it keeps. A call names its
//! instance (`Target::Inst`), and a call through a fn value calls each closure of its set, so
//! nothing here widens a set or folds a trait's impls.
use crate::escape::escape;
use crate::inputs::Cx;
use crate::shape::{Kind, Shape, Stage};
use crate::{overlap, Fx, Pl, Root, Step};
use bind::fields_only;
use cpl_base::msg::Msg;
use cpl_diag::codes;
use cpl_ir::ir::{Arg, Expr, Place, Stmt, Target, EK};
use cpl_ir::ir::{Func, FuncKey, Mode, Site};
use cpl_ir::prog::{CTy, Program};
use cpl_ty::roles::Role;
use cpl_ty::ty::Ty;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// What one instance does to its callers' places, by parameter position.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct Summary {
    pub fx: Fx,
    pub keeps: BTreeSet<usize>,
}

pub(crate) struct Walk<'a, T: Stage> {
    /// The walked instance's state, fresh for each (`instance`).
    pub b: Body<T>,
    pub d: &'a dyn Cx,
    pub p: &'a dyn Shape<T>,
    /// Each global's name, and whether it is a `var` or a temporary.
    pub globals: &'a [cpl_ir::ir::GlobalRow],
    pub sums: HashMap<usize, Summary>,
    /// The instance being walked.
    pub cur: usize,
    pub next: u32,
    /// Bindings whose value the caller lent (heap parameters).
    pub borrowed: BTreeSet<Root>,
    /// The instances that build a literal the program wrote.
    pub literals: BTreeSet<usize>,
    /// The instances that are methods: what their result views is cut from the receiver.
    pub receivers: BTreeSet<usize>,
    pub copies: BTreeSet<(usize, Site)>,
    /// The reads R05.2.2's type-parameter copy makes a deep copy of at a heap instance.
    hidden: BTreeSet<(usize, Site)>,
    pub last: cpl_ir::last::Last,
    pub report: bool,
    /// Each binding's sources where the reporting walk binds it (`cpl-driver --dump-own`).
    pub binds: Vec<Bound>,
}

impl<T: Stage> Walk<'_, T> {
    /// The place an IR place names, as own's path: fields and literal keys.
    pub fn pl(&self, p: &Place<T>) -> Option<Pl> {
        match p {
            Place::Local(l) => Some(Pl::whole(Root::Local(*l))),
            Place::Global(g) => Some(Pl::whole(Root::Global(*g))),
            Place::Named(n) => Some(Pl::whole(Root::Global(self.p.named(n)?))),
            Place::Field(b, i) | Place::Variant(b, i) => {
                let mut q = self.pl(b)?;
                q.path.push(Step::Field(*i));
                Some(q)
            }
            Place::Slot(b, k) => {
                let mut q = self.pl(b)?;
                if let Some(c) = self.b.consts.get(k) {
                    q.path.push(Step::Key(*c));
                }
                Some(q)
            }
            Place::Deref(b) | Place::Through(b) => self.pl(b),
        }
    }
    /// The instances a call can run: its target, or each closure of a fn value's set.
    pub fn callees(&self, t: &Target<T>, f: Option<&Expr<T>>) -> Vec<usize> {
        self.p.callees(t, f)
    }
    fn body(&self, i: usize) -> &cpl_ir::ir::Func<T> {
        self.p.get(i).expect("a walked body")
    }
    /// Instances in callee-first order; a recursive group is walked until its summaries stop
    /// growing (they only grow, so this ends).
    pub fn order(&self) -> Vec<usize> {
        fn visit<T: Stage>(w: &Walk<T>, i: usize, seen: &mut Vec<bool>, out: &mut Vec<usize>) {
            if std::mem::replace(&mut seen[i], true) {
                return;
            }
            let mut cs = Vec::new();
            calls_in(&w.body(i).body, &mut |t, f| cs.extend(w.callees(t, f)));
            for c in cs {
                visit(w, c, seen, out);
            }
            out.push(i);
        }
        let (mut seen, mut out) = (vec![false; self.p.len()], Vec::new());
        for i in 0..self.p.len() {
            visit(self, i, &mut seen, &mut out);
        }
        out
    }
}

impl<T: Stage> Walk<'_, T> {
    fn f(&self) -> &cpl_ir::ir::Func<T> {
        self.body(self.cur)
    }
    /// R1, with a fn value plain: what it lends are its captures, held to R05.10.2 apart.
    /// A local the lowering made: it lives for one statement, holding what it was given.
    /// Binds `r` to `e`; if `e` is a closure, records its captures and returns the file
    /// body's bindings it reaches as globals (R05.10.2).
    fn closure_bound(&mut self, r: Root, e: &Expr<T>) -> BTreeSet<Pl> {
        let Some(c) = self.closure_caps(e) else {
            return BTreeSet::new();
        };
        let mut uses = BTreeSet::new();
        if let (true, Some(sum)) = (self.cur == self.p.main(), self.sums.get(&c.0)) {
            let g = |p: &&Pl| matches!(p.root, Root::Global(_));
            uses.extend(sum.fx.reads.iter().chain(&sum.fx.writes).filter(g).cloned());
        }
        self.b.caps.insert(r, c);
        uses
    }
    fn closure_caps(&self, e: &Expr<T>) -> Option<(usize, Vec<Place<T>>)> {
        match &e.kind {
            EK::Inject(x) | EK::Widen(x) => self.closure_caps(x),
            // A generator value is the closure it holds (R07.6.2).
            EK::MakeStruct(xs) if self.walks(&e.ty) => {
                xs.first().and_then(|x| self.closure_caps(x))
            }
            EK::MakeClosure(xs) => {
                let i = self.p.closure(&e.ty)?;
                let caps = (xs.iter())
                    .map(|x| match &x.kind {
                        EK::AddrOf(p) | EK::Copy(p) | EK::Lent(p) => Some(p.clone()),
                        _ => None,
                    })
                    .collect::<Option<Vec<_>>>()?;
                Some((i, caps))
            }
            _ => None,
        }
    }
    /// A field whose type, in the generic fn this instance comes from, is a type parameter.
    fn generic_field(&self, p: &Place<T>) -> bool {
        let Place::Field(b, i) = p else { return false };
        let Place::Local(l) = &**b else { return false };
        self.p.declared(self.cur, *l).param_fields.contains(i)
    }
    fn place_root_ty(&self, p: &Place<T>) -> Option<T> {
        match p {
            Place::Local(l) => self.root_ty(Root::Local(*l)).cloned(),
            Place::Global(g) => self.root_ty(Root::Global(*g)).cloned(),
            _ => None,
        }
    }
    fn root_ty(&self, r: Root) -> Option<&T> {
        match r {
            Root::Local(l) => self.f().locals.get(l),
            Root::Global(g) => self.p.global(g),
        }
    }
    /// What the bindings in `what` borrow in turn.
    fn through(&self, what: &BTreeSet<Pl>) -> BTreeSet<Pl> {
        (what.iter())
            .flat_map(|p| self.b.lent.get(&p.root).into_iter().flatten().cloned())
            .collect()
    }
    /// A generator value holds what it walks, as a view does (R07.6.2).
    fn walks(&self, t: &T) -> bool {
        matches!(self.p.kind(t), Kind::Struct(s) if Some(s) == self.d.role_struct(Role::Recipe))
    }
    fn temp(&self, r: Root) -> bool {
        match r {
            Root::Local(l) => self.f().temps.get(l).copied().unwrap_or(true),
            Root::Global(g) => self.globals.get(g).is_none_or(|g| g.temp),
        }
    }
    /// The place an argument lends: a temp holding a spilled binding stands for that binding.
    fn lent_pl(&self, p: &Place<T>) -> Option<Pl> {
        let q = self.pl(p)?;
        Some(match self.b.spilled.get(&q.root) {
            Some(s) => Pl {
                root: s.root,
                path: [&s.path[..], &q.path[..]].concat(),
            },
            None => q,
        })
    }
    /// An element read out of a container: a `var` made from it is a copy (R05.3.1).
    fn elem_read(&self, e: &Expr<T>) -> bool {
        match &e.kind {
            EK::Call(t, ..) => (self.p.direct(t))
                .is_some_and(|i| !self.declares_lends(i) && !self.holds_lend(&e.ty)),
            EK::Copy(p) => self
                .pl(p)
                .is_some_and(|q| q.path.is_empty() && self.b.elems.contains(&q.root)),
            _ => false,
        }
    }
    fn spill(&mut self, temp: Root, e: &Expr<T>) {
        match self.elem_read(e) {
            true => self.b.elems.insert(temp),
            false => self.b.elems.remove(&temp),
        };
        match self.makes(e) && self.p.stores(&e.ty) {
            true => self.b.made.insert(temp),
            false => self.b.made.remove(&temp),
        };
        let whole = match &e.kind {
            EK::Copy(p) if !self.p.plain(&e.ty) => self.pl(p).filter(|q| {
                q.path.is_empty() && !self.temp(q.root) && !self.borrowed.contains(&q.root)
            }),
            _ => None,
        };
        match whole {
            Some(q) => self.b.spilled.insert(temp, q),
            None => self.b.spilled.remove(&temp),
        };
    }
    fn var(&self, r: Root) -> bool {
        match r {
            Root::Local(l) => self.f().vars.get(l).copied().unwrap_or(false),
            Root::Global(g) => self.globals.get(g).is_some_and(|g| g.mutable),
        }
    }
    /// Whether a value of `t` can hold a lend: a view, a fn value or a generator value. A `var`
    /// made from any other value is its own copy: it borrows only what the fn was lent (R05.3.1).
    fn holds_lend(&self, t: &T) -> bool {
        fn go<T: Stage>(w: &Walk<T>, t: &T, depth: usize) -> bool {
            match w.p.kind(t) {
                Kind::View | Kind::FnValue => true,
                Kind::Struct(_) if w.walks(t) => true,
                Kind::Struct(_) => depth >= 8 || w.p.parts(t).iter().any(|f| go(w, f, depth + 1)),
                Kind::Raw(t) => go(w, t, depth + 1),
                _ => false,
            }
        }
        go(self, t, 0)
    }
    /// A fn value each of whose members captures nothing holds nothing.
    fn captures_nothing(&self, t: &T) -> bool {
        self.p.captures_nothing(t)
    }
    /// Whether a value of `t` has a fn value in it, which holds its captures.
    fn holds_fn(&self, t: &T, depth: usize) -> bool {
        match self.p.kind(t) {
            Kind::FnValue => true,
            Kind::Struct(_) if depth < 8 => {
                (self.p.parts(t).iter()).any(|f| self.holds_fn(f, depth + 1))
            }
            _ => false,
        }
    }
    /// A new binding of `r` (a loop body's `var` each turn among them) holds nothing yet.
    fn bind(&mut self, r: Root) {
        self.b.frozen.remove(&r);
        self.b.built.remove(&r);
        self.b.payloads.remove(&r);
        self.next += 1;
        self.b.decl.insert(r, (self.b.scopes.clone(), self.next));
    }
    fn block(&mut self, b: &[Stmt<T>], fx: &mut Fx) {
        self.next += 1;
        self.b.scopes.push(self.next);
        b.iter().for_each(|s| self.stmt(s, fx));
        self.b.scopes.pop();
    }
    /// R8: a lent value is kept only in storage that dies no later than what it borrows.
    fn keep(&mut self, storage: Root, what: &BTreeSet<Pl>) {
        if what.is_empty() {
            return;
        }
        if self.temp(storage) {
            self.b
                .lent
                .entry(storage)
                .or_default()
                .extend(what.iter().cloned());
            return;
        }
        self.b
            .lent
            .entry(storage)
            .or_default()
            .extend(what.iter().cloned());
    }
    /// Stores `what` into `storage`: a type-parameter parameter is the fn's to keep (R05.2.2),
    /// anything else lent is held to R8. A value lent from `storage` itself is free again.
    fn store(&mut self, storage: Root, mut what: BTreeSet<Pl>) {
        what.retain(|p| p.root != storage);
        // Storage with no declaration is a parameter's; a lowering temp is no storage of its own.
        if !self.b.decl.contains_key(&storage) && !self.temp(storage) {
            let ps: Vec<usize> = self.f().params.iter().map(|p| p.0).collect();
            let own: Vec<usize> = (what.iter())
                .filter_map(|p| match p.root {
                    Root::Local(l) => ps.iter().position(|x| *x == l).filter(|_| self.of_param(l)),
                    Root::Global(_) => None,
                })
                .collect();
            what.retain(
                |p| !matches!(p.root, Root::Local(l) if ps.contains(&l) && self.of_param(l)),
            );
            self.b.kept.extend(own);
        }
        self.keep(storage, &what);
    }
    /// The places the value of `e` lends: a borrowed binding, or what a binding was given.
    /// What `place_copies` makes of an argument: a viewable place not copied in is viewed.
    fn settle_arg<'a>(&self, a: &'a Arg<T>) -> Cow<'a, Arg<T>> {
        match a {
            Arg::Value(Expr {
                kind: EK::Pass(p, true, s),
                ..
            }) if !self.copies.contains(&(self.cur, *s)) => Cow::Owned(Arg::View(p.clone())),
            a => Cow::Borrowed(a),
        }
    }
    /// A passed place the walk copies in is fresh; any other reads as the place itself.
    fn unpass<'e>(&self, e: &'e Expr<T>) -> Option<Cow<'e, Expr<T>>> {
        match &e.kind {
            EK::Pass(_, _, s) if self.copies.contains(&(self.cur, *s)) => None,
            EK::Pass(p, ..) => Some(Cow::Owned(Expr {
                kind: EK::Copy(p.clone()),
                ..e.clone()
            })),
            _ => Some(Cow::Borrowed(e)),
        }
    }
    fn sources(&self, e: &Expr<T>) -> BTreeSet<Pl> {
        let Some(e) = self.unpass(e) else {
            return BTreeSet::new();
        };
        let e = &*e;
        // A plain value (an `Int` field read among them) holds nothing; fn values hold captures.
        if self.p.plain(&e.ty) && !self.holds_fn(&e.ty, 0) || self.captures_nothing(&e.ty) {
            return BTreeSet::new();
        }
        let mut out = BTreeSet::new();
        // What a receiver's view cuts from a temporary holding its own value (R07.5.10).
        let mut cut = BTreeSet::new();
        if matches!(self.p.kind(&e.ty), Kind::Scalar) {
            return out;
        }
        match &e.kind {
            EK::Copy(p) | EK::Lent(p) | EK::AddrOf(p) | EK::Pass(p, ..) => {
                if let Some(q) = self.pl(p) {
                    out.extend(self.b.lent.get(&q.root).into_iter().flatten().cloned());
                    // A plain value read out is a copy: it holds only what its binding was given.
                    // So is a field of a type parameter's type: each instance copies it (R05.2.2).
                    // A fn value read out of a borrowed binding still holds what it borrows.
                    let fn_value = matches!(self.p.kind(&e.ty), Kind::FnValue);
                    let copy = matches!(e.kind, EK::Copy(_))
                        && (self.p.plain(&e.ty) && !fn_value || self.generic_field(p));
                    if self.temp(q.root) || copy {
                        return out;
                    }
                    if self.borrowed.contains(&q.root)
                        || !q.path.is_empty()
                        || !matches!(e.kind, EK::Copy(_))
                    {
                        out.insert(q);
                    }
                }
            }
            // A field read into a struct moves into it (R05.2.2): it holds what the base holds.
            // A plain field or a type parameter's is a copy, as read anywhere (`sources(x)`).
            EK::MakeStruct(xs) => xs.iter().for_each(|x| match &x.kind {
                EK::Copy(p @ Place::Field(..))
                    if fields_only(p) && !self.p.plain(&x.ty) && !self.generic_field(p) =>
                {
                    if let Some(q) = self.pl(p) {
                        out.extend(self.b.lent.get(&q.root).into_iter().flatten().cloned());
                        if self.borrowed.contains(&q.root) {
                            out.insert(Pl::whole(q.root));
                        }
                    }
                }
                _ => out.extend(self.sources(x)),
            }),
            EK::MakeClosure(xs) => xs.iter().for_each(|x| out.extend(self.sources(x))),
            EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => out = self.sources(x),
            EK::Call(t, args, _) if self.p.direct(t).is_some() => {
                let i = &self.p.direct(t).unwrap_or_default();
                let lends = self.lends(*i);
                for (k, a) in args.iter().enumerate() {
                    // A result lends through a type parameter only where it is not plain (758).
                    if !lends.contains(&k) || self.p.plain_keep(t, k) {
                        continue;
                    }
                    match &*self.settle_arg(a) {
                        Arg::Value(v) => self.lent_value(e, *i, k, v, &mut out, &mut cut),
                        Arg::View(p) | Arg::Lend(p) => {
                            if let Some(mut q) = self.lent_pl(p) {
                                out.extend(self.b.lent.get(&q.root).into_iter().flatten().cloned());
                                // R05.8.2: `s[k]` at a literal `k` lends only that element.
                                if let (
                                    0,
                                    [_, Arg::Value(Expr {
                                        kind: EK::Int(k), ..
                                    })],
                                ) = (k, &args[..])
                                {
                                    q.path.push(Step::Key(*k));
                                }
                                out.insert(q);
                            }
                        }
                    }
                }
            }
            EK::Intr(n, args, _) => {
                for k in n.lends() {
                    match args.get(*k).map(|a| self.settle_arg(a)).as_deref() {
                        Some(Arg::Value(v)) => out.extend(self.sources(v)),
                        Some(Arg::View(p) | Arg::Lend(p)) => out.extend(self.lent_pl(p)),
                        None => {}
                    }
                }
            }
            _ => {}
        }
        // A temp is never a source itself, what it holds already is, unless a view is cut from
        // the value it holds: that dies at the end of its statement (R07.5.10). A fresh value
        // passed to any other parameter moves in.
        out.retain(|p| !self.temp(p.root));
        out.extend(cut);
        out
    }
    fn reads(&mut self, e: &Expr<T>, fx: &mut Fx) {
        match &e.kind {
            EK::Copy(p) | EK::Lent(p) | EK::AddrOf(p) | EK::Pass(p, ..) | EK::Tag(p) => {
                if let Some(q) = self.pl(p) {
                    fx.reads.insert(q);
                }
            }
            EK::MakeStruct(xs) | EK::MakeClosure(xs) => xs.iter().for_each(|x| self.reads(x, fx)),
            EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => self.reads(x, fx),
            EK::Call(t, args, _) => {
                let cs = self.callees(t, None);
                self.call(e.site, (&cs, Some(t)), &[], self.cell_call(&cs), args, fx);
            }
            EK::Intr(n, args, _) => {
                self.call(e.site, (&[], None), n.keeps(), false, args, fx);
            }
            EK::CallValue(c, args, _) => {
                self.reads(c, fx);
                let mut cs = self.callees(&Target::Case, Some(c));
                let mut args: Vec<Arg<T>> = args.to_vec();
                // A known closure's captures are its first parameters: what the body does to them
                // it does to the captured places (R05.10.3).
                if let EK::Copy(p @ (Place::Local(_) | Place::Global(_) | Place::Named(_))) =
                    &c.kind
                {
                    let r = self.pl(p);
                    if let Some((i, caps)) = r.and_then(|r| self.b.caps.get(&r.root).cloned()) {
                        cs = vec![i];
                        args = caps.into_iter().map(Arg::View).chain(args).collect();
                    }
                }
                self.call(e.site, (&cs, None), &[], self.cell_call(&cs), &args, fx);
            }
            _ => {}
        }
    }
    /// R2: binding or assigning a heap binding (or a field path under it) moves it.
    fn take(&mut self, e: &Expr<T>) {
        let Some(e) = self.unpass(e) else { return };
        let e = &*e;
        let reads = match &e.kind {
            EK::MakeStruct(xs) => &xs[..],
            _ => std::slice::from_ref(e),
        };
        for x in reads {
            if let EK::Copy(p @ Place::Field(..)) = &x.kind {
                if self.generic_field(p) && !self.p.plain(&x.ty) {
                    self.hidden.insert((self.cur, x.site));
                }
            }
        }
        // A struct built from `a.xs` (a record update among them) moves the path (R12.11.4).
        if let EK::MakeStruct(xs) = &e.kind {
            return xs.iter().for_each(|x| self.take_path(x));
        }
        // A field read is a lend of it (R05.3.5): `let b = a.xs` moves nothing.
        if let EK::Copy(Place::Local(_) | Place::Global(_) | Place::Named(_)) = &e.kind {
            self.take_path(e)
        }
    }
    fn take_path(&mut self, e: &Expr<T>) {
        let EK::Copy(p) = &e.kind else { return };
        if !fields_only(p) {
            return;
        }
        let Some(q) = self.pl(p) else { return };
        // A lowering temp is read where the lowering says; it is no binding to move.
        if self.temp(q.root) {
            return;
        }
        // A value of a type parameter's type is copied by each instance that must (R05.2.2).
        let generic = matches!(q.root, Root::Local(l) if self.of_param(l));
        let moves = self.b.decl.contains_key(&q.root)
            && !self.borrowed.contains(&q.root)
            && !self.b.lent.contains_key(&q.root)
            && !self.p.plain(&e.ty);
        if moves && generic {
            self.hidden.insert((self.cur, e.site));
        }
        if moves && !generic {
            // A binding moved out holds no loans any more.
            if q.path.is_empty() {
                self.b.frozen.remove(&q.root);
            }
        }
    }
    /// One call (R10): arguments, and what each instance it can run does by its summary.
    /// Returns what it holds for reading and for writing while it runs.
    fn call(
        &mut self,
        site: u32,
        (cs, target): (&[usize], Option<&Target<T>>),
        kept: &[usize],
        cell: bool,
        args: &[Arg<T>],
        fx: &mut Fx,
    ) -> (BTreeSet<Pl>, BTreeSet<Pl>) {
        let mut places: Vec<Option<Pl>> = (args.iter())
            .map(|a| match a {
                Arg::View(p) | Arg::Lend(p) => self.lent_pl(p),
                Arg::Value(v) => match &v.kind {
                    EK::Copy(p) | EK::Pass(p, ..) => self.lent_pl(p),
                    _ => None,
                },
            })
            .collect();
        // R05.8.2: a cell lent at a literal `k` (`s[k]`) reaches only that element, and one at
        // a variable's key only the element that key names.
        if let (true, [Arg::View(_) | Arg::Lend(_), Arg::Value(k)], Some(Some(q))) =
            (cell, args, places.first_mut())
        {
            match &k.kind {
                EK::Int(k) => q.path.push(Step::Key(*k)),
                EK::Copy(Place::Local(l)) | EK::Pass(Place::Local(l), ..) => {
                    q.path.push(match self.b.consts.get(l) {
                        Some(c) => Step::Key(*c),
                        None => Step::At(Root::Local(*l)),
                    })
                }
                EK::Copy(Place::Global(g)) | EK::Pass(Place::Global(g), ..) => {
                    q.path.push(Step::At(Root::Global(*g)))
                }
                _ => {}
            }
        }
        let mut captured = BTreeSet::new();
        let (mut other, mut keeps) = (
            Fx::default(),
            kept.iter().copied().collect::<BTreeSet<usize>>(),
        );
        for c in cs {
            let Some(sum) = self.sums.get(c) else {
                continue;
            };
            // A generic body keeps through its type parameters, which a call may make plain.
            let plain = |k: &usize| target.is_some_and(|t| self.p.plain_keep(t, *k));
            keeps.extend(sum.keeps.iter().copied().filter(|k| !plain(k)));
            let ps: Vec<usize> = self.body(*c).params.iter().map(|p| p.0).collect();
            let map = |p: &Pl| match p.root {
                Root::Global(_) => Some(p.clone()),
                Root::Local(l) => {
                    let i = ps.iter().position(|x| *x == l)?;
                    let mut q = places.get(i)?.clone()?;
                    q.path.extend(p.path.iter().copied());
                    Some(q)
                }
            };
            // What it does through its own parameters is the argument's access, not another way in.
            let through = |p: &&Pl| matches!(p.root, Root::Local(_));
            let (tr, ot): (Vec<&Pl>, Vec<&Pl>) = sum.fx.reads.iter().partition(through);
            let (tw, ow): (Vec<&Pl>, Vec<&Pl>) = sum.fx.writes.iter().partition(through);
            other.reads.extend(ot.into_iter().filter_map(map));
            other.writes.extend(ow.into_iter().filter_map(map));
            fx.reads.extend(tr.into_iter().filter_map(map));
            // A write through a viewed parameter is a closure's write to what it captured: the
            // call writes that place (R05.10.3).
            let viewed = |p: &&&Pl| match p.root {
                Root::Local(l) => (ps.iter().position(|x| *x == l))
                    .is_some_and(|i| matches!(args.get(i), Some(Arg::View(_)))),
                Root::Global(_) => false,
            };
            captured.extend(tw.iter().filter(viewed).filter_map(|p| map(p)));
            fx.writes.extend(tw.into_iter().filter_map(map));
            other.held.extend(sum.fx.held.iter().filter_map(map));
        }
        // R05.10.3: a closure passed in may be called there; what it does to its captures the
        // call does another way.
        fn peel<T: Stage>(e: &Expr<T>) -> &Expr<T> {
            match &e.kind {
                EK::Inject(x) | EK::Widen(x) => peel(x),
                _ => e,
            }
        }
        let mut via = BTreeSet::new();
        for a in args {
            let Arg::Value(v) = a else { continue };
            // A closure made in the argument itself is called there with what it captures.
            let (i, caps) = match &peel(v).kind {
                EK::Copy(p) => {
                    let Some(c) = self.pl(p).and_then(|q| self.b.caps.get(&q.root).cloned()) else {
                        continue;
                    };
                    via.extend(self.pl(p).map(|q| q.root));
                    c
                }
                _ => match self.closure_caps(v) {
                    Some(c) => c,
                    None => continue,
                },
            };
            let Some(sum) = self.sums.get(&i) else {
                continue;
            };
            let Some(callee) = self.p.get(i) else {
                continue;
            };
            let ps: Vec<usize> = callee.params.iter().map(|p| p.0).collect();
            let map = |p: &Pl| match p.root {
                Root::Local(l) => {
                    let at = ps.iter().position(|x| *x == l)?;
                    let mut q = self.pl(caps.get(at)?)?;
                    q.path.extend(p.path.iter().copied());
                    Some(q)
                }
                Root::Global(_) => Some(p.clone()),
            };
            other.reads.extend(sum.fx.reads.iter().filter_map(map));
            other.writes.extend(sum.fx.writes.iter().filter_map(map));
        }
        // R4: the callee keeps the value it was called with, so a passed place the call also
        // writes is copied in; any other is viewed.
        let mut copied = vec![false; args.len()];
        for (i, (a, p)) in args.iter().zip(&places).enumerate() {
            let (
                Arg::Value(Expr {
                    kind: EK::Pass(_, _, s),
                    ty,
                    ..
                }),
                Some(p),
            ) = (a, p)
            else {
                continue;
            };
            if !self.p.plain(ty) && other.writes.iter().any(|w| overlap(w, p)) {
                copied[i] = true;
                self.copies.insert((self.cur, *s));
            }
        }
        let args: Vec<Arg<T>> = args
            .iter()
            .map(|a| self.settle_arg(a).into_owned())
            .collect();
        let args = &args[..];
        let viewed = |i: usize| match &args[i] {
            Arg::View(_) => true,
            Arg::Value(v) => matches!(v.kind, EK::Pass(_, true, _)) && !copied[i],
            Arg::Lend(_) => false,
        };
        let (mut lent, mut held): (BTreeSet<Pl>, BTreeSet<Pl>) = Default::default();
        for (i, (a, p)) in args.iter().zip(&places).enumerate() {
            if let (true, Some(p)) = (viewed(i), p) {
                held.insert(p.clone());
            }
            match (a, p) {
                (Arg::Lend(_), Some(p)) => {
                    lent.insert(p.clone());
                }
                (Arg::Value(v), _) if !viewed(i) => self.reads(v, fx),
                (_, Some(p)) => {
                    fx.reads.insert(p.clone());
                }
                _ => {}
            }
        }
        let mut kept = BTreeSet::new();
        for (i, a) in args.iter().enumerate() {
            // A copy holds nothing of the place it was made from.
            if !keeps.contains(&i) || copied[i] {
                continue;
            }
            // A parameter of a type parameter's type that a callee keeps is kept by this fn too,
            // whatever its type is in this instance (R05.2.2).
            let place = match a {
                Arg::Value(Expr {
                    kind: EK::Copy(p) | EK::Pass(p, ..),
                    ..
                })
                | Arg::View(p)
                | Arg::Lend(p) => Some(p),
                Arg::Value(_) => None,
            };
            if let Some(Place::Local(l)) = place {
                let ps: Vec<usize> = self.f().params.iter().map(|p| p.0).collect();
                if let Some(at) = ps.iter().position(|x| x == l).filter(|_| self.of_param(*l)) {
                    self.b.kept.insert(at);
                }
            }
            match a {
                // A kept view is copied in: it holds what its place holds (R05.2.2).
                Arg::View(p)
                | Arg::Value(Expr {
                    kind: EK::Pass(p, true, _),
                    ..
                }) => {
                    // R2: a whole binding a callee keeps is moved into it.
                    if let (Place::Local(_) | Place::Global(_) | Place::Named(_), Some(ty)) =
                        (p, self.place_root_ty(p))
                    {
                        let e = Expr {
                            kind: EK::Copy(p.clone()),
                            ty,
                            site,
                        };
                        self.take_path(&e);
                    }
                    let Some(q) = self.pl(p) else { continue };
                    kept.extend(self.b.lent.get(&q.root).into_iter().flatten().cloned());
                    if self.borrowed.contains(&q.root) || !q.path.is_empty() {
                        kept.insert(q);
                    }
                }
                Arg::Value(v) => {
                    self.take(v);
                    kept.extend(self.sources(v));
                }
                Arg::Lend(p) => kept.extend(self.pl(p)),
            }
        }
        for p in lent.clone() {
            self.store(p.root, kept.clone());
        }
        // R2: a struct built as an argument takes what it is built from, once the call has read it.
        for (i, a) in args.iter().enumerate() {
            if let (
                false,
                Arg::Value(
                    v @ Expr {
                        kind: EK::MakeStruct(_),
                        ..
                    },
                ),
            ) = (keeps.contains(&i), a)
            {
                self.take(v);
            }
        }
        fx.writes.extend(lent.iter().cloned());
        held.extend(other.held.iter().cloned());
        fx.add(&other);
        (held, lent)
    }
    fn stmt(&mut self, s: &Stmt<T>, fx: &mut Fx) {
        self.last.stmt(s);
        match s {
            // A passed place saved before a later operand runs, or a tuple's part read before
            // its places are written: a copy, or nothing if viewed. It borrows nothing.
            Stmt::Let(_, e) if matches!(e.kind, EK::Pass(..)) => self.reads(e, fx),
            Stmt::Let(l, e) => {
                self.reads(e, fx);
                // A temp the lowering made holds the place it was read from; it moves nothing.
                let temp = self.temp(Root::Local(*l));
                if temp {
                    self.spill(Root::Local(*l), e);
                }
                // A struct built into a temp still takes what it is built from.
                if !temp || matches!(e.kind, EK::MakeStruct(_)) {
                    self.take(e);
                }
                if let EK::Int(k) = e.kind {
                    self.b.consts.insert(*l, k);
                }
                let uses = self.closure_bound(Root::Local(*l), e);
                self.bind(Root::Local(*l));
                if let EK::MakeStruct(xs) = &e.kind {
                    self.note_built(Root::Local(*l), xs);
                }
                let read = if let EK::Copy(p) = &e.kind {
                    self.pl(p)
                } else {
                    None
                };
                copies_payload(&mut self.b.payloads, Root::Local(*l), e, read);
                let mut src = self.sources_into(&Pl::whole(Root::Local(*l)), e);
                if self.var(Root::Local(*l)) && self.elem_read(e) {
                    src.retain(|p| {
                        self.borrowed.contains(&p.root)
                            || fresh(&self.b.made, &self.b.spilled, &self.b.lent, p.root)
                    });
                }
                // A spill of a borrowed binding or of a field path is a lend of it; a spill of a
                // whole owned binding is that value.
                // A temp that owns a call's fresh value is an owner: its payload moves out.
                if let (true, EK::Copy(p)) = (temp && !self.p.plain(&e.ty), &e.kind) {
                    src.extend(self.pl(p).filter(|q| {
                        (!q.path.is_empty() || self.borrowed.contains(&q.root))
                            && !fresh(&self.b.made, &self.b.spilled, &self.b.lent, q.root)
                    }));
                }
                // A fn value holds only its captures' names: they are borrowed per call, so a
                // write between calls is no conflict (R05.10.3).
                let closure = self.closure_caps(e).is_some();
                if (!self.p.plain(&e.ty) || self.walks(&e.ty)) && !src.is_empty() && !closure {
                    self.b.frozen.insert(Root::Local(*l), src.clone());
                }
                src.extend(uses);
                // A closure holds what its captures borrow, as a view does (R05.7.1).
                if closure {
                    let through = self.through(&src);
                    if !through.is_empty() {
                        self.b
                            .frozen
                            .entry(Root::Local(*l))
                            .or_default()
                            .extend(through);
                    }
                }
                if !src.is_empty() {
                    self.b.lent.remove(&Root::Local(*l));
                    self.keep(Root::Local(*l), &src);
                }
                if self.report {
                    let r = Root::Local(*l);
                    (self.binds).extend(bound(self.cur, r, &self.b.frozen, &self.b.lent));
                }
            }
            Stmt::Assign(p, e) => {
                self.reads(e, fx);
                let mut walked = BTreeSet::new();
                if let Some(q) = self.pl(p).filter(|q| q.path.is_empty()) {
                    let uses = self.closure_bound(q.root, e);
                    // A generator value holds the heap state it walks, not plain counters (R07.6.2).
                    if !self.walks(&e.ty) {
                        walked = self.through(&uses);
                    } else {
                        let heap = |p: &&Pl| self.root_ty(p.root).is_some_and(|t| !self.p.plain(t));
                        walked = uses.iter().filter(heap).cloned().collect();
                    }
                    if !uses.is_empty() {
                        self.b.lent.entry(q.root).or_default().extend(uses);
                    }
                }
                if let Some(q) = self
                    .pl(p)
                    .filter(|q| q.path.is_empty() && self.temp(q.root))
                {
                    self.spill(q.root, e);
                }
                // A branch's value written to the lowering's temp moves nothing, as at its `let`.
                if let (Place::Local(l), true) = (
                    p,
                    matches!(p, Place::Local(l) if self.temp(Root::Local(*l))),
                ) {
                    if let (false, EK::Copy(q)) = (self.p.plain(&e.ty), &e.kind) {
                        let held = self.pl(q).filter(|q| {
                            (!q.path.is_empty() || self.borrowed.contains(&q.root))
                                && !fresh(&self.b.made, &self.b.spilled, &self.b.lent, q.root)
                        });
                        let mut src = self.sources(e);
                        src.extend(held);
                        self.b.lent.entry(Root::Local(*l)).or_default().extend(src);
                        return;
                    }
                }
                self.take(e);
                if let Some(q) = self.pl(p) {
                    if q.path.is_empty() {
                        // The file body's `let` binds a global where it is first written.
                        if self.cur == self.p.main() && !self.b.decl.contains_key(&q.root) {
                            self.bind(q.root);
                        }
                    }
                    if q.path.is_empty() {
                        let read = if let EK::Copy(p) = &e.kind {
                            self.pl(p)
                        } else {
                            None
                        };
                        copies_payload(&mut self.b.payloads, q.root, e, read);
                    }
                    let mut what = self.sources_into(&q, e);
                    if q.path.is_empty() && self.var(q.root) && self.elem_read(e) {
                        what.retain(|p| {
                            self.borrowed.contains(&p.root)
                                || fresh(&self.b.made, &self.b.spilled, &self.b.lent, p.root)
                        });
                    }
                    if q.path.is_empty() && !walked.is_empty() {
                        self.b
                            .frozen
                            .entry(q.root)
                            .or_default()
                            .extend(walked.iter().cloned());
                    }
                    if q.path.is_empty()
                        && (!self.p.plain(&e.ty) || self.walks(&e.ty))
                        && !what.is_empty()
                    {
                        self.b
                            .frozen
                            .entry(q.root)
                            .or_default()
                            .extend(what.iter().cloned());
                    }
                    self.store(q.root, what);
                    // The file body's `let`s are globals, bound where first written.
                    if self.report && q.path.is_empty() && matches!(q.root, Root::Global(_)) {
                        let r = q.root;
                        (self.binds).extend(bound(self.cur, r, &self.b.frozen, &self.b.lent));
                    }
                    fx.writes.insert(q);
                }
            }
            Stmt::Expr(e) | Stmt::Fact(e) => self.reads(e, fx),
            Stmt::Yield(e) => {
                self.reads(e, fx);
                // R05.10.2: a yielded value over the generator's own locals lives only as long
                // as the walk.
                let ps: BTreeSet<Root> = self.f().params.iter().map(|p| Root::Local(p.0)).collect();
                let own = |p: &Pl| matches!(p.root, Root::Local(_)) && !ps.contains(&p.root);
                let mut v = e;
                while let EK::Inject(x) | EK::Widen(x) = &v.kind {
                    v = x;
                }
                let caps = self.closure_caps(v).map(|(_, ps)| ps).unwrap_or_default();
                fx.yields_own |= self.sources(e).iter().any(own)
                    || caps.iter().filter_map(|p| self.pl(p)).any(|q| own(&q));
            }
            Stmt::Return(e) => e.iter().for_each(|e| {
                self.reads(e, fx);
            }),
            Stmt::Check { cond, .. } => self.reads(cond, fx),
            Stmt::If(c, a, b) => {
                self.reads(c, fx);
                self.block(a, fx);
                self.block(b, fx);
            }
            Stmt::Loop(a, b, _) => {
                self.block(a, fx);
                self.block(b, fx);
            }
            Stmt::Switch(c, arms) => {
                self.reads(c, fx);
                arms.iter().for_each(|a| self.block(a, fx));
            }
            // R12: the callee's lends are live for the walk, and the body runs inside the call.
            Stmt::Region {
                target,
                args,
                var,
                body,
                body_site: _,
                site,
                lend,
                bound: _,
            } => {
                let cs = self.callees(target, None);
                // Only a lender's item is a cell of what it is given (R05.8.2).
                let (mut held, lent) = self.call(*site, (&cs, Some(target)), &[], *lend, args, fx);
                if *lend {
                    fx.cells.extend(lent.iter().cloned());
                }
                // A walk of a generator value uses it, and holds what it holds (R07.6.2).
                if let Target::Value(x) = target {
                    self.reads(x, fx);
                    let root = match &x.kind {
                        EK::Copy(p) => self.pl(p).map(|q| q.root),
                        _ => None,
                    };
                    held.extend(
                        root.and_then(|r| self.b.lent.get(&r))
                            .into_iter()
                            .flatten()
                            .cloned(),
                    );
                }
                // What the walked value lends is held as long as it is (R05.5.3).
                for a in args {
                    match &*self.settle_arg(a) {
                        Arg::Value(v) => match &v.kind {
                            EK::Copy(p) => {
                                let r = self.pl(p).map(|q| q.root);
                                held.extend(
                                    r.and_then(|r| self.b.lent.get(&r))
                                        .into_iter()
                                        .flatten()
                                        .cloned(),
                                )
                            }
                            _ => held.extend(self.sources(v)),
                        },
                        Arg::View(p) | Arg::Lend(p) => {
                            let r = self.pl(p).map(|q| q.root);
                            held.extend(
                                r.and_then(|r| self.b.lent.get(&r))
                                    .into_iter()
                                    .flatten()
                                    .cloned(),
                            )
                        }
                    }
                }
                self.bind(Root::Local(*var));
                // The walk lends each item for one turn (R12).
                let frame = cs
                    .iter()
                    .any(|c| self.sums.get(c).is_some_and(|s| s.fx.yields_own));
                if frame || !self.p.plain(&self.f().locals[*var]) && !self.of_param(*var) {
                    self.borrowed.insert(Root::Local(*var));
                }
                let mut inner = Fx::default();
                self.block(body, &mut inner);
                let own = Root::Local(*var);
                inner.reads.retain(|p| p.root != own);
                inner.writes.retain(|p| p.root != own);
                fx.add(&inner);
            }
            Stmt::Event(cpl_ir::ir::EventPoint { vals: xs, .. }) => {
                xs.iter().for_each(|x| self.reads(x, fx))
            }
            Stmt::Break | Stmt::Continue | Stmt::LendOut(_) | Stmt::Drop(_) => {}
        }
    }
    /// Whether a local's type in the generic fn holds a type parameter.
    fn of_param(&self, l: usize) -> bool {
        self.p.declared(self.cur, l).of_param
    }
}

/// Whether temp `r` holds storage a call made, owned by no binding and lent by nothing: it
/// dies at the end of its statement (R07.5.10).
fn fresh(
    made: &BTreeSet<Root>,
    spilled: &BTreeMap<Root, Pl>,
    lent: &BTreeMap<Root, BTreeSet<Pl>>,
    r: Root,
) -> bool {
    made.contains(&r) && !spilled.contains_key(&r) && !lent.contains_key(&r)
}

/// Ownership of every instance link made: callees first, each summarized for its callers.
/// A walk over `p`'s bodies, nothing settled yet.
fn walker<'a, T: Stage>(
    d: &'a dyn Cx,
    p: &'a dyn Shape<T>,
    globals: &'a [cpl_ir::ir::GlobalRow],
) -> Walk<'a, T> {
    let keyed = |pick: &dyn Fn(cpl_ty::ty::FnId) -> bool| -> BTreeSet<usize> {
        (0..p.len())
            .filter(|&i| match p.get(i).map(|f| &f.key) {
                Some(FuncKey::Decl(f) | FuncKey::Ctx(f, _)) => pick(*f),
                _ => false,
            })
            .collect()
    };
    // A literal the program wrote (`[a, b]` through the `@literal("[]")` impl, `"s"` through
    // `@role(str_literal)`) is the program's value, not a call's temporary (R07.5.10).
    let literals = keyed(&|f| d.literal_maker(f));
    // A method's result is cut from its receiver; a fresh value passed to any other parameter
    // moves in, unless the signature says the result `lends` it.
    let receivers = keyed(&|f| d.has_receiver(f));
    Walk {
        d,
        b: Body::default(),
        p,
        globals,
        sums: HashMap::new(),
        cur: p.main(),
        next: 0,
        borrowed: BTreeSet::new(),
        literals,
        receivers,
        copies: BTreeSet::new(),
        hidden: BTreeSet::new(),
        last: cpl_ir::last::Last::default(),
        report: false,
        binds: vec![],
    }
}

/// What the bodies among `b` that `outside` does not answer do to their callers' places,
/// settled.
pub(crate) fn lends_of(
    d: &dyn Cx,
    b: &crate::generic::Bodies,
    rows: &[cpl_ir::ir::GlobalRow],
    outside: &std::collections::BTreeMap<FuncKey, Summary>,
) -> std::collections::BTreeMap<FuncKey, Summary> {
    let mut w = walker(d, b as &dyn Shape<Ty>, rows);
    let key = |i: usize| &b.funcs[i].key;
    for i in 0..b.funcs.len() {
        if let Some(s) = outside.get(key(i)) {
            w.sums.insert(i, s.clone());
        }
    }
    let order: Vec<usize> = (w.order().into_iter())
        .filter(|&i| !outside.contains_key(key(i)))
        .collect();
    w.settle(&order);
    (order.iter())
        .filter_map(|&i| Some((key(i).clone(), w.sums.get(&i)?.clone())))
        .collect()
}

mod after;
mod bind;
mod body;
pub(crate) use body::Body;
mod cache;
mod calls;
mod lent;
pub use after::after;
pub(crate) use after::generic_insts;
pub(crate) use cache::cache_calls;
pub(crate) use calls::calls_in;

impl<T: Stage> Walk<'_, T> {
    /// Summaries only grow, so a recursive group settles.
    fn settle(&mut self, order: &[usize]) {
        loop {
            let mut changed = false;
            for &i in order {
                let s = self.instance(i);
                changed |= self.sums.get(&i) != Some(&s);
                self.sums.insert(i, s);
            }
            if !changed {
                break;
            }
        }
    }
    fn instance(&mut self, i: usize) -> Summary {
        self.cur = i;
        let p = self.p;
        p.enter(i);
        let f = p.get(i).expect("a walked body");
        self.last = cpl_ir::last::Last::new(&f.body);
        self.b = Body::default();
        // A `var` param and a lambda's own params are values the body owns; captures are lent.
        let own = |k: usize| matches!(f.key, FuncKey::Lambda(_)) && k >= f.n_captures;
        self.borrowed = (f.params.iter().enumerate())
            .filter(|(k, (l, m))| !own(*k) && *m != Mode::Own && !self.p.plain(&f.locals[*l]))
            .map(|(_, p)| p)
            .map(|(l, _)| Root::Local(*l))
            .collect();
        // An owned param is a binding the body can move out of (R05.2.3).
        for (_, (l, _)) in (f.params.iter().enumerate()).filter(|(k, (l, m))| {
            *k >= f.n_captures && (own(*k) || *m == Mode::Own) && !self.p.plain(&f.locals[*l])
        }) {
            self.bind(Root::Local(*l));
        }
        let mut fx = Fx::default();
        let body = &f.body;
        self.block(body, &mut fx);
        let ps: Vec<usize> = f.params.iter().map(|p| p.0).collect();
        let keep = |p: &Pl| match p.root {
            Root::Global(_) => true,
            Root::Local(l) => ps.contains(&l),
        };
        // To a caller an element the callee touches is its container: `mut a[l]` passed to a fn
        // that writes `a` is lent twice (R05.10.3).
        let cut = |s: &mut BTreeSet<Pl>| {
            *s = std::mem::take(s)
                .into_iter()
                .filter(keep)
                .map(|mut p| {
                    let keyed = |s: &Step| matches!(s, Step::At(_) | Step::Key(_));
                    if let Some(k) = p.path.iter().position(keyed) {
                        p.path.truncate(k);
                    }
                    p
                })
                .collect();
        };
        cut(&mut fx.reads);
        cut(&mut fx.writes);
        cut(&mut fx.held);
        fx.cells.clear();
        Summary {
            fx,
            // What the result lends is the caller's to keep, not kept by the call.
            keeps: {
                let lends = self.lends(i);
                let mut k = std::mem::take(&mut self.b.kept);
                k.retain(|p| !lends.contains(p));
                k
            },
        }
    }
}

/// A binding or a field path under one: a place a value moves out of whole.
/// What ownership decides: its errors, and which passed places (`EK::Pass`, by instance and
/// site) are copies (`place_copies`).
#[derive(Default)]
pub struct Owned {
    pub errors: Vec<Msg>,
    pub copies: BTreeSet<(usize, Site)>,
    pub binds: Vec<Bound>,
    /// Each (instance, site) where a value of a type parameter's type, a heap value in that
    /// instance, is copied rather than moved or lent (R05.2.2): `next_hidden_generic_copies`.
    pub hidden_generic_copies: BTreeSet<(usize, Site)>,
}

/// `r`'s binding in instance `inst`, if it freezes or lends any place.
fn bound(
    inst: usize,
    r: Root,
    frozen: &BTreeMap<Root, BTreeSet<Pl>>,
    lent: &BTreeMap<Root, BTreeSet<Pl>>,
) -> Option<Bound> {
    let (frozen, lent) = (frozen.get(&r), lent.get(&r));
    if frozen.is_none() && lent.is_none() {
        return None;
    }
    let all = |ps: Option<&BTreeSet<Pl>>| ps.into_iter().flatten().cloned().collect();
    Some(Bound {
        inst,
        local: r,
        frozen: all(frozen),
        lent: all(lent),
    })
}

/// A local where it is bound, in instance `inst`: the places a write to which conflicts with it
/// while it is used (`frozen`, E0602) and the places it lends (`lent`, R8), as own holds them.
/// The facade names them for `--dump-own`.
#[derive(Debug)]
pub struct Bound {
    pub inst: usize,
    pub local: Root,
    pub frozen: Vec<Pl>,
    pub lent: Vec<Pl>,
}

/// Notes `r` as a copy of the payload `e` reads at `read`, directly or through a temp: the
/// places it holds go in `payloads`.
fn copies_payload<T: Stage>(
    payloads: &mut BTreeMap<Root, BTreeSet<Pl>>,
    r: Root,
    e: &Expr<T>,
    read: Option<Pl>,
) {
    let held = match read {
        Some(q) if payload_read(e) => BTreeSet::from([q]),
        Some(q) if q.path.is_empty() => payloads.get(&q.root).cloned().unwrap_or_default(),
        _ => BTreeSet::new(),
    };
    if held.is_empty() {
        payloads.remove(&r);
    } else {
        payloads.insert(r, held);
    }
}
/// A read of a place inside an enum's payload (`Place::Variant`), as a pattern binds one.
fn payload_read<T: Stage>(e: &Expr<T>) -> bool {
    fn inside<T: Stage>(p: &Place<T>) -> bool {
        match p {
            Place::Variant(..) => true,
            Place::Field(b, _) => inside(b),
            _ => false,
        }
    }
    matches!(&e.kind, EK::Copy(p) if inside(p))
}
