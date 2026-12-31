//! What a closure brings to a call (R05.10.3, R05.10.4, R05.10.14). A call is one access to
//! everything it touches, including what its closure arguments, a held closure and the called
//! fn reach through their captures; those accesses must not conflict with each other or with a
//! lend the call runs inside. A closure's captures are read from its body, which this scope
//! wrote (decision 761).
use super::{named, root, var_name, Var};
use crate::generic::Bodies;
use cpl_base::msg::Msg;
use cpl_diag::codes;
use cpl_ir::ir::{Arg, EventPoint, Expr, Func, Place, Stmt, Target, EK};
use cpl_ty::ty::Ty;
use std::collections::{BTreeMap, BTreeSet};

mod cells;
mod debug;

/// A variable, or a path into it: `s.a` and `s.b` are apart (R05.10.3), and so are `a[0]` and
/// `a[2]` (R05.8.2).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Pl {
    pub(super) var: Var,
    path: Vec<Step>,
}

/// One step under a variable: a field, or the cell at a literal key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Step {
    Field(usize),
    Key(i64),
}

impl Pl {
    pub(super) fn whole(var: Var) -> Pl {
        Pl {
            var,
            path: Vec::new(),
        }
    }
    /// The cell at literal key `k` of this place.
    pub(super) fn cell(mut self, k: i64) -> Pl {
        self.path.push(Step::Key(k));
        self
    }
    /// The fields this place goes through under its variable, up to the first cell.
    pub(super) fn fields(&self) -> impl Iterator<Item = usize> + '_ {
        (self.path.iter()).map_while(|s| match s {
            Step::Field(i) => Some(*i),
            Step::Key(_) => None,
        })
    }
    pub(super) fn overlaps(&self, o: &Pl) -> bool {
        self.var == o.var && self.path.iter().zip(&o.path).all(|(a, b)| a == b)
    }
}

/// The place `p` names, its field path cut at the first cell or variant, with whether it is
/// still open to more fields.
fn pl_open(b: &Bodies, p: &Place<Ty>) -> Option<(Pl, bool)> {
    match p {
        // A walked field may be any field: its path stops at its value.
        Place::Walked(_, q, _) => pl_open(b, q).map(|(x, _)| (x, false)),
        Place::Local(_) | Place::Global(_) | Place::Named(_) => Some((
            Pl {
                var: root(b, p)?,
                path: Vec::new(),
            },
            true,
        )),
        Place::Field(q, i) => {
            let (mut x, open) = pl_open(b, q)?;
            if open {
                x.path.push(Step::Field(*i));
            }
            Some((x, open))
        }
        Place::Deref(q) | Place::Through(q) => pl_open(b, q),
        Place::Variant(q, _) | Place::Slot(q, _) => pl_open(b, q).map(|(x, _)| (x, false)),
    }
}

/// The variable slot `p` is a path into.
fn base(p: &Place<Ty>) -> &Place<Ty> {
    match p {
        Place::Field(q, _)
        | Place::Walked(_, q, _)
        | Place::Variant(q, _)
        | Place::Deref(q)
        | Place::Slot(q, _)
        | Place::Through(q) => base(q),
        Place::Local(_) | Place::Global(_) | Place::Named(_) => p,
    }
}

pub(super) fn pl(b: &Bodies, p: &Place<Ty>) -> Option<Pl> {
    pl_open(b, p).map(|(x, _)| x)
}

/// The places a use reads and writes.
#[derive(Clone, Default, Debug)]
pub(super) struct Touch {
    reads: BTreeSet<Pl>,
    writes: BTreeSet<Pl>,
}

impl Touch {
    pub(super) fn is_empty(&self) -> bool {
        self.reads.is_empty() && self.writes.is_empty()
    }
    fn add(&mut self, o: &Touch) {
        self.reads.extend(o.reads.iter().cloned());
        self.writes.extend(o.writes.iter().cloned());
    }
    /// A variable one of the two writes and the other uses.
    fn clash(&self, o: &Touch) -> Option<Var> {
        let hit = |w: &BTreeSet<Pl>, t: &Touch| {
            let on = |p: &Pl| t.reads.iter().chain(&t.writes).any(|q| p.overlaps(q));
            w.iter().find(|p| on(p)).map(|p| p.var)
        };
        hit(&self.writes, o).or_else(|| hit(&o.writes, self))
    }
}

/// One argument of a call, as the call touches it.
struct Part {
    touch: Touch,
    /// A fn value, or a value holding one: the callee reaches its captures only by calling it.
    closure: bool,
    /// A fn value that takes a fn: the callee may hand it the call's other closure arguments.
    takes_fn: bool,
}

/// A place a body names, by how it uses it, or a fn it calls.
pub(super) enum Use<'e> {
    Read(&'e Place<Ty>),
    Write(&'e Place<Ty>),
    Call(&'e Target<Ty>),
    /// A call through a fn value.
    CallValue(&'e Expr<Ty>),
}

pub(super) struct Conflicts<'a> {
    b: &'a Bodies<'a>,
    f: &'a Func<Ty>,
    /// What the lends of the regions the walk is inside hold.
    held: Vec<Touch>,
    /// What the lender regions the walk is inside lend, each for its whole body.
    lent: Vec<Touch>,
    /// What using each variable's closure, or the closures its value holds, touches.
    vals: BTreeMap<Var, Touch>,
    /// The cells the lender regions the walk is inside lend.
    cells: Vec<cells::Cell>,
    /// Pairs of variables a condition proved unequal here (`if i != j`).
    ne: Vec<(Var, Var)>,
    /// Each temp a call's value was put in, so `debug` sees the call it was hoisted from.
    hoisted: BTreeMap<usize, Expr<Ty>>,
    pub(super) errors: Vec<Msg>,
}

impl<'a> Conflicts<'a> {
    pub(super) fn new(b: &'a Bodies<'a>, i: usize) -> Self {
        let f = b.funcs[i];
        Conflicts {
            b,
            f,
            held: Vec::new(),
            lent: Vec::new(),
            vals: BTreeMap::new(),
            cells: Vec::new(),
            ne: Vec::new(),
            hoisted: BTreeMap::new(),
            errors: Vec::new(),
        }
    }
    pub(super) fn run(&mut self) {
        let f = self.f;
        self.block(&f.body);
    }
    fn block(&mut self, b: &[Stmt<Ty>]) {
        b.iter().for_each(|s| self.stmt(s));
    }
    fn stmt(&mut self, s: &Stmt<Ty>) {
        match s {
            // A walk reads as a loop over its fields (check.md 5.3a).
            Stmt::Walk { body, .. } => self.stmt(&Stmt::Loop(body.clone(), Vec::new(), 0)),
            Stmt::Let(l, e) => {
                self.hoist(*l, e);
                self.bind(Some(Var::Local(*l)), e);
                self.forget(Var::Local(*l));
            }
            Stmt::Assign(p, e) => {
                self.bind(root(self.b, p), e);
                if let Some(v) =
                    root(self.b, p).filter(|_| matches!(p, Place::Local(_) | Place::Global(_)))
                {
                    self.forget(v);
                }
            }
            Stmt::Return(Some(e)) | Stmt::Yield(e) | Stmt::Expr(e) | Stmt::Fact(e) => self.expr(e),
            Stmt::If(c, a, b) => {
                self.expr(c);
                let ((yes, no), outer) = (Self::unequal(c), self.ne.clone());
                self.ne.extend(yes);
                self.block(a);
                let after_a = std::mem::replace(&mut self.ne, outer.clone());
                self.ne.extend(no);
                self.block(b);
                let after_b = std::mem::take(&mut self.ne);
                self.ne = (outer.into_iter())
                    .filter(|p| after_a.contains(p) && after_b.contains(p))
                    .collect();
            }
            Stmt::Switch(c, arms) => {
                self.expr(c);
                arms.iter().for_each(|a| self.block(a));
            }
            Stmt::Loop(body, step, _) => {
                let mut changed = BTreeSet::new();
                self.assigned(body, &mut changed);
                self.assigned(step, &mut changed);
                changed.into_iter().for_each(|v| self.forget(v));
                self.block(body);
                self.block(step);
            }
            Stmt::Region {
                target,
                args,
                body,
                site,
                bound,
                lend,
                ..
            } => self.region(*site, target, args, body, *bound, *lend && !*bound),
            Stmt::Event(EventPoint { vals, .. }) => vals.iter().for_each(|x| self.expr(x)),
            Stmt::Return(None)
            | Stmt::Break
            | Stmt::Continue
            | Stmt::Check { .. }
            | Stmt::LendOut(_)
            | Stmt::Drop(_) => {}
        }
    }
    fn bind(&mut self, v: Option<Var>, e: &Expr<Ty>) {
        self.expr(e);
        let Some(v) = v else { return };
        let t = self.value(e);
        if t.is_empty() {
            self.vals.remove(&v);
        } else {
            self.vals.insert(v, t);
        }
    }
    fn expr(&mut self, e: &Expr<Ty>) {
        match &e.kind {
            EK::WalkBuild { each, .. } => self.expr(each),
            EK::MakeStruct(xs) | EK::MakeClosure(xs) => xs.iter().for_each(|x| self.expr(x)),
            EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => self.expr(x),
            EK::Call(t, args, site) => {
                self.args(args);
                self.debug_changes(*site, t, args);
                self.call(*site, Some(t), None, args);
                self.in_lender(*site, args);
            }
            EK::Intr(_, args, site) => {
                self.args(args);
                self.call(*site, None, None, args);
                self.in_lender(*site, args);
            }
            EK::CallValue(g, args, site) => {
                self.expr(g);
                self.args(args);
                self.call(*site, None, Some(g), args);
                self.in_lender(*site, args);
            }
            EK::Int(_)
            | EK::TypeValue(_)
            | EK::F64(_)
            | EK::Bool(_)
            | EK::Unit
            | EK::Text(_)
            | EK::DomLen(_)
            | EK::DomLo(_)
            | EK::DomHeld(_)
            | EK::DomCounted(_)
            | EK::HasBound(..)
            | EK::Copy(_)
            | EK::Move(_)
            | EK::Pass(..)
            | EK::AddrOf(_)
            | EK::Lent(_)
            | EK::Tag(_) => {}
        }
    }
    fn args(&mut self, args: &[Arg<Ty>]) {
        for a in args {
            if let Arg::Value(x) = a {
                self.expr(x);
            }
        }
    }
    /// R10 for what closures bring: the called fn's captures, a called value's, and each
    /// closure argument's, against the call's other arguments and the lends it runs inside.
    fn call(&mut self, site: u32, t: Option<&Target<Ty>>, g: Option<&Expr<Ty>>, args: &[Arg<Ty>]) {
        self.twice_in_call(site, args);
        let parts: Vec<Part> = args.iter().map(|a| self.part(a)).collect();
        let mut callee = match t.and_then(|t| self.b.direct(t)) {
            Some(j) => self.body_touch(j, &[], &mut BTreeSet::new()),
            None => Touch::default(),
        };
        if let Some(g) = g {
            callee.add(&self.value(g));
        }
        self.written_arg(site, &callee, args);
        let mut brought = callee.clone();
        parts
            .iter()
            .filter(|p| p.closure)
            .for_each(|p| brought.add(&p.touch));
        if let Some(v) = inner_clash(&callee, &parts) {
            let n = var_name(self.b, self.f, v);
            self.err(site, format!("{n} is lent to this call, and a closure it runs uses it too; one of the two writes it"));
        } else if let Some((v, h)) = self
            .held
            .iter()
            .find_map(|h| brought.clash(h).map(|v| (v, h)))
        {
            let n = var_name(self.b, self.f, v);
            // Both writing it lends it twice for writing (R05.10.3); else it is used while lent.
            let both = (h.writes.iter()).any(|p| brought.writes.iter().any(|q| p.overlaps(q)));
            let code = if both {
                codes::LENT_TWICE
            } else {
                codes::USED_WHILE_LENT
            };
            self.err_as(code, site, format!("{n} is lent while this call runs, and a closure it runs uses it; one of the two writes it"));
        }
    }
    /// R10: a place lent to a call whose fn writes it, through its captures or top-level state,
    /// is one call accessing it twice, and one of the two writes it (R9).
    fn written_arg(&mut self, site: u32, callee: &Touch, args: &[Arg<Ty>]) {
        for a in args {
            let Arg::Value(Expr {
                kind: EK::Pass(p, _, _),
                ty,
                ..
            }) = a
            else {
                continue;
            };
            let Some(q) = (!self.b.plain(ty)).then(|| pl(self.b, p)).flatten() else {
                continue;
            };
            if callee.writes.iter().any(|w| w.overlaps(&q)) {
                let n = var_name(self.b, self.f, q.var);
                self.err(
                    site,
                    format!("{n} is lent to this call, and the fn it calls writes it"),
                );
                return;
            }
        }
    }
    /// A generator or lender call: its arguments are held while `body` runs; a lender that is
    /// no place binding (`sole`) lends them, and its cell, for the whole body.
    fn region(
        &mut self,
        site: u32,
        target: &Target<Ty>,
        args: &[Arg<Ty>],
        body: &[Stmt<Ty>],
        bound: bool,
        sole: bool,
    ) {
        self.args(args);
        self.call(site, Some(target), None, args);
        let mut held = Touch::default();
        // A place binding's cell is held across statements: a clash with it is a use
        // while lent, the keep check's (R05.7.7).
        for a in args.iter().filter(|_| !bound) {
            match a {
                Arg::View(p) => held.reads.extend(pl(self.b, p)),
                Arg::Lend(p) => held.writes.extend(pl(self.b, p)),
                Arg::Value(_) => {}
            }
        }
        self.lent.extend(sole.then(|| held.clone()));
        self.held.push(held);
        let cell = sole.then(|| self.cell(args)).flatten();
        if let Some(c) = &cell {
            self.lend_cell(site, c);
        }
        let n = self.cells.len();
        self.cells.extend(cell);
        self.block(body);
        self.cells.truncate(n);
        self.held.pop();
        if sole {
            self.lent.pop();
        }
    }
    /// A call inside a lender's body that uses what the lender lends (R05.10.3).
    /// A cell argument is the cells rule's, which knows keys proven apart.
    fn in_lender(&mut self, site: u32, args: &[Arg<Ty>]) {
        let mut direct = Touch::default();
        for a in args {
            match a {
                Arg::Lend(p) if !cells::in_cell(p) => direct.writes.extend(pl(self.b, p)),
                Arg::View(p) if !cells::in_cell(p) => direct.reads.extend(pl(self.b, p)),
                Arg::Lend(_) | Arg::View(_) | Arg::Value(_) => {}
            }
        }
        let Some((v, h)) = (self.lent.iter()).find_map(|h| direct.clash(h).map(|v| (v, h))) else {
            return;
        };
        let n = var_name(self.b, self.f, v);
        let both = (h.writes.iter()).any(|p| direct.writes.iter().any(|q| p.overlaps(q)));
        let code = if both {
            codes::LENT_TWICE
        } else {
            codes::USED_WHILE_LENT
        };
        let log = self.b.log.at(&self.f.name);
        cpl_base::ev!(
            log,
            Own,
            Debug,
            "conflict.lender",
            var = n.as_str(),
            site = site
        );
        self.err_as(code, site, format!("{n} is lent by the lender this runs in, and this call uses it; one of the two writes it"));
    }
    fn part(&self, a: &Arg<Ty>) -> Part {
        let plain = |touch| Part {
            touch,
            closure: false,
            takes_fn: false,
        };
        let on = |p: &Place<Ty>| pl(self.b, p).into_iter().collect::<BTreeSet<_>>();
        match a {
            Arg::View(p) => plain(Touch {
                reads: on(p),
                writes: BTreeSet::new(),
            }),
            Arg::Lend(p) => plain(Touch {
                reads: BTreeSet::new(),
                writes: on(p),
            }),
            Arg::Value(x) => {
                let touch = self.value(x);
                if !touch.is_empty() || is_fn(&x.ty) {
                    Part {
                        touch,
                        closure: true,
                        takes_fn: self.takes_fn(&x.ty),
                    }
                } else {
                    let reads = named(x).into_iter().filter_map(|p| pl(self.b, p)).collect();
                    plain(Touch {
                        reads,
                        writes: BTreeSet::new(),
                    })
                }
            }
        }
    }
    /// What using the value of `e` touches through the closures it is or holds (R05.10.14).
    /// The variables calling the fn values `e` holds reaches: moving one while `e` lives
    /// leaves the call a moved-out value (E0607).
    pub(super) fn reach(&self, e: &Expr<Ty>) -> BTreeSet<Var> {
        let t = self.value(e);
        t.reads.iter().chain(&t.writes).map(|p| p.var).collect()
    }
    fn value(&self, e: &Expr<Ty>) -> Touch {
        match &e.kind {
            EK::WalkBuild { each, .. } => self.value(each),
            EK::MakeClosure(xs) => match self.b.closure(&e.ty) {
                Some(j) => {
                    let caps: Vec<Option<Pl>> = (xs.iter())
                        .map(|x| named(x).first().and_then(|p| pl(self.b, p)))
                        .collect();
                    self.body_touch(j, &caps, &mut BTreeSet::new())
                }
                None => Touch::default(),
            },
            EK::MakeStruct(xs) => xs.iter().fold(Touch::default(), |mut t, x| {
                t.add(&self.value(x));
                t
            }),
            EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => self.value(x),
            EK::Copy(p) | EK::Move(p) | EK::Pass(p, ..) => {
                match root(self.b, p).and_then(|v| self.vals.get(&v)) {
                    Some(t) => t.clone(),
                    None => self.typed(&e.ty, 0),
                }
            }
            EK::Int(_)
            | EK::TypeValue(_)
            | EK::F64(_)
            | EK::Bool(_)
            | EK::Unit
            | EK::Text(_)
            | EK::DomLen(_)
            | EK::DomLo(_)
            | EK::DomHeld(_)
            | EK::DomCounted(_)
            | EK::HasBound(..)
            | EK::AddrOf(_)
            | EK::Lent(_)
            | EK::Tag(_)
            | EK::Intr(..)
            | EK::Call(..)
            | EK::CallValue(..) => Touch::default(),
        }
    }
    /// What the closures a value of `t` holds touch, as far as their types tell: top-level
    /// state, since a lambda's captured locals are its maker's.
    fn typed(&self, t: &Ty, depth: usize) -> Touch {
        if let Some(j) = self.b.closure(t) {
            self.body_touch(j, &[], &mut BTreeSet::new())
        } else if let Ty::Mut(t) = t {
            self.typed(t, depth)
        } else if let (Ty::Struct(..), true) = (t, depth < 4) {
            (self.b.parts(t).iter()).fold(Touch::default(), |mut a, t| {
                a.add(&self.typed(t, depth + 1));
                a
            })
        } else {
            Touch::default()
        }
    }
    /// What running body `j` touches in this body's terms: top-level state, and its captures
    /// as `caps` names them; the bodies it calls by name included.
    fn body_touch(&self, j: usize, caps: &[Option<Pl>], seen: &mut BTreeSet<usize>) -> Touch {
        let mut t = Touch::default();
        if !seen.insert(j) {
            return t;
        }
        let f = self.b.funcs[j];
        let top = self.b.top_code(j);
        let var = |p: &Place<Ty>| {
            if !top && matches!(base(p), Place::Global(_)) {
                return None;
            }
            let q = pl(self.b, p)?;
            let Var::Local(l) = q.var else { return Some(q) };
            let k = f.params[..f.n_captures].iter().position(|(x, _)| *x == l)?;
            let mut c = caps.get(k)?.clone()?;
            c.path.extend(q.path);
            Some(c)
        };
        let mut uses = Vec::new();
        uses_in(&f.body, &mut uses);
        for u in uses {
            match u {
                Use::Read(p) => t.reads.extend(var(p)),
                Use::Write(p) => {
                    let w = var(p);
                    if let Some(w) = &w {
                        let log = self.b.log.at(&f.name);
                        cpl_base::ev!(log, Own, Debug, "touch.write", var = format!("{:?}", w.var));
                    }
                    t.writes.extend(w);
                }
                Use::Call(c) => {
                    if let Some(k) = self.b.direct(c) {
                        t.add(&self.body_touch(k, &[], seen));
                    }
                }
                Use::CallValue(_) => {}
            }
        }
        t
    }
    /// Whether a fn value of type `t` takes a fn among its parameters.
    fn takes_fn(&self, t: &Ty) -> bool {
        if let Ty::Mut(t) = t {
            self.takes_fn(t)
        } else if let Ty::Fn(ps, ..) = t {
            ps.iter().any(is_fn)
        } else {
            self.b.closure(t).is_some_and(|j| {
                let f = self.b.funcs[j];
                (f.params[f.n_captures..].iter()).any(|(l, _)| f.locals.get(*l).is_some_and(is_fn))
            })
        }
    }
    fn err(&mut self, site: u32, m: String) {
        self.err_as(codes::USED_WHILE_LENT, site, m);
    }
    fn err_as(&mut self, code: cpl_diag::Code, site: u32, m: String) {
        let m = Msg::verdict(code, m);
        let at = self.f.sites.get(site as usize).cloned();
        self.errors.push(at.map_or(m.clone(), |at| Msg::at(at, m)));
    }
}

/// A conflict among one call's accesses that a closure brings: the called fn's or a closure
/// argument's against the other arguments, and closure arguments against each other when one
/// may be handed the others (R05.10.4).
fn inner_clash(callee: &Touch, parts: &[Part]) -> Option<Var> {
    let closures: Vec<&Part> = parts.iter().filter(|p| p.closure).collect();
    for a in parts.iter().filter(|p| !p.closure) {
        // A read argument whose source the called fn writes is its own value (R05.2.6).
        let by = |c: &&Part| c.touch.clash(&a.touch);
        let called = (!a.touch.writes.is_empty())
            .then(|| callee.clash(&a.touch))
            .flatten();
        if let Some(v) = called.or_else(|| closures.iter().find_map(by)) {
            return Some(v);
        }
    }
    for (k, c) in closures.iter().enumerate() {
        let handed = |d: &&&Part| c.takes_fn || d.takes_fn;
        if let Some(v) = closures[k + 1..]
            .iter()
            .filter(handed)
            .find_map(|d| c.touch.clash(&d.touch))
        {
            return Some(v);
        }
    }
    None
}

fn is_fn(t: &Ty) -> bool {
    if let Ty::Mut(t) = t {
        return is_fn(t);
    }
    matches!(t, Ty::Fn(..) | Ty::Clo(_))
}

pub(super) fn uses_in<'e>(ss: &'e [Stmt<Ty>], out: &mut Vec<Use<'e>>) {
    for s in ss {
        match s {
            Stmt::Walk { body, .. } => uses_in(body, out),
            Stmt::Let(_, e)
            | Stmt::Return(Some(e))
            | Stmt::Yield(e)
            | Stmt::Expr(e)
            | Stmt::Fact(e) => uses_of(e, out),
            Stmt::Assign(p, e) => {
                out.push(Use::Write(p));
                uses_of(e, out);
            }
            Stmt::If(c, a, b) => {
                uses_of(c, out);
                uses_in(a, out);
                uses_in(b, out);
            }
            Stmt::Switch(c, arms) => {
                uses_of(c, out);
                arms.iter().for_each(|a| uses_in(a, out));
            }
            Stmt::Loop(body, step, _) => {
                uses_in(body, out);
                uses_in(step, out);
            }
            Stmt::Region {
                target, args, body, ..
            } => {
                out.push(Use::Call(target));
                uses_args(args, out);
                uses_in(body, out);
            }
            Stmt::Event(EventPoint { vals, .. }) => vals.iter().for_each(|x| uses_of(x, out)),
            Stmt::Return(None)
            | Stmt::Break
            | Stmt::Continue
            | Stmt::Check { .. }
            | Stmt::LendOut(_)
            | Stmt::Drop(_) => {}
        }
    }
}

pub(super) fn uses_of<'e>(e: &'e Expr<Ty>, out: &mut Vec<Use<'e>>) {
    out.extend(named(e).into_iter().map(Use::Read));
    match &e.kind {
        EK::WalkBuild { each, .. } => uses_of(each, out),
        EK::MakeStruct(xs) | EK::MakeClosure(xs) => xs.iter().for_each(|x| uses_of(x, out)),
        EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => uses_of(x, out),
        EK::Call(t, args, _) => {
            out.push(Use::Call(t));
            uses_args(args, out);
        }
        EK::Intr(_, args, _) => uses_args(args, out),
        EK::CallValue(g, args, _) => {
            out.push(Use::CallValue(g));
            uses_of(g, out);
            uses_args(args, out);
        }
        EK::Int(_)
        | EK::TypeValue(_)
        | EK::F64(_)
        | EK::Bool(_)
        | EK::Unit
        | EK::Text(_)
        | EK::DomLen(_)
        | EK::DomLo(_)
        | EK::DomHeld(_)
        | EK::DomCounted(_)
        | EK::HasBound(..)
        | EK::Copy(_)
        | EK::Move(_)
        | EK::Pass(..)
        | EK::AddrOf(_)
        | EK::Lent(_)
        | EK::Tag(_) => {}
    }
}

/// The variables of body `i` a call writes through what the called fn, or the fn value `g`,
/// reaches: its captures and top-level state, through any depth of calls (R10).
pub(super) fn call_writes(
    b: &Bodies,
    i: usize,
    vals: &BTreeMap<Var, Touch>,
    t: Option<&Target<Ty>>,
    g: Option<&Expr<Ty>>,
) -> Vec<Var> {
    call_touch(b, i, vals, t, g)
        .writes
        .iter()
        .map(|p| p.var)
        .collect()
}

/// The variables of body `i` a call reads through what the called fn, or the fn value `g`,
/// reaches: a closure uses its captures in place at each call (R06.2).
pub(super) fn call_reads(
    b: &Bodies,
    i: usize,
    vals: &BTreeMap<Var, Touch>,
    t: Option<&Target<Ty>>,
    g: Option<&Expr<Ty>>,
) -> Vec<Var> {
    let touch = call_touch(b, i, vals, t, g);
    (touch.reads.iter().chain(&touch.writes))
        .map(|p| p.var)
        .collect()
}

/// What using the value of `e` in body `i` touches through the closures it holds, where `vals`
/// says what each variable's closures touch: what a binding of it records.
pub(super) fn bound_touch(
    b: &Bodies,
    i: usize,
    vals: &BTreeMap<Var, Touch>,
    e: &Expr<Ty>,
) -> Touch {
    let mut c = Conflicts::new(b, i);
    c.vals = vals.clone();
    c.value(e)
}

/// What a call to `t`, or through the fn value `g`, from body `i` reads and writes; `vals` as
/// in `bound_touch`.
fn call_touch(
    b: &Bodies,
    i: usize,
    vals: &BTreeMap<Var, Touch>,
    t: Option<&Target<Ty>>,
    g: Option<&Expr<Ty>>,
) -> Touch {
    let mut c = Conflicts::new(b, i);
    c.vals = vals.clone();
    let mut touch = match t.and_then(|t| b.direct(t)) {
        Some(j) => c.body_touch(j, &[], &mut BTreeSet::new()),
        None => Touch::default(),
    };
    if let Some(g) = g {
        touch.add(&c.value(g));
    }
    touch
}

pub(super) fn uses_args<'e>(args: &'e [Arg<Ty>], out: &mut Vec<Use<'e>>) {
    for a in args {
        match a {
            Arg::View(p) => out.push(Use::Read(p)),
            Arg::Lend(p) => out.push(Use::Write(p)),
            Arg::Value(x) => uses_of(x, out),
        }
    }
}
