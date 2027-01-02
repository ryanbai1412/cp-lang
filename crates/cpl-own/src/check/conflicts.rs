//! What a closure brings to a call (R05.10.3, R05.10.4, R05.10.14). A call is one access to
//! everything it touches, including what its closure arguments, a held closure and the called
//! fn reach through their captures; those accesses must not conflict with each other or with a
//! lend the call runs inside. A closure's captures are read from its body, which this scope
//! wrote (decision 761).
use super::place::{pl, Pl};
use super::{named, root, var_name, Var};
use crate::generic::Bodies;
use cpl_base::msg::Msg;
use cpl_diag::codes;
use cpl_ir::ir::{Arg, EventPoint, Expr, Func, FuncKey, Passed, Place, Stmt, Target, EK};
use cpl_ty::ty::Ty;
use std::collections::{BTreeMap, BTreeSet};

mod cells;
mod debug;
use super::reach::{Effects, Touch};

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
    /// File bindings still waiting for their initializer in main or this test case.
    pending: BTreeSet<usize>,
    /// The cells the lender regions the walk is inside lend.
    cells: Vec<cells::Cell>,
    /// Pairs of variables a condition proved unequal here (`if i != j`).
    ne: Vec<(Var, Var)>,
    /// Each temp a call's or a made struct's value was put in, so `debug` sees what it was
    /// hoisted from.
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
            pending: BTreeSet::new(),
            cells: Vec::new(),
            ne: Vec::new(),
            hoisted: BTreeMap::new(),
            errors: Vec::new(),
        }
    }
    fn effects(&self) -> Effects<'_> {
        Effects::new(self.b, &self.vals)
    }

    pub(super) fn run(&mut self) {
        let f = self.f;
        self.pending = initializers(self.b, f);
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
                if let Place::Global(g) = p {
                    self.pending.remove(g);
                }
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
        Effects::bind(self.b, &mut self.vals, v, e);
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
            | EK::Kept(..)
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
            if let Arg::Value(Passed(_, x)) = a {
                self.expr(x);
            }
        }
    }
    /// R10 for what closures bring: the called fn's captures, a called value's, and each
    /// closure argument's, against the call's other arguments and the lends it runs inside.
    fn call(&mut self, site: u32, t: Option<&Target<Ty>>, g: Option<&Expr<Ty>>, args: &[Arg<Ty>]) {
        self.twice_in_call(site, args);
        let parts: Vec<Part> = args.iter().map(|a| self.part(a)).collect();
        let callee = self.effects().callee_touch(t, g);
        // R06.1.7. Follow the same transitive calls as the lend check. Passing
        // a closure alone does not call it, so inspect only the callee here.
        let pending = |p: &&Pl| matches!(p.var, Var::Global(g) if self.pending.contains(&g));
        if let Some(p) = callee.reads.iter().chain(&callee.writes).find(pending) {
            let name = var_name(self.b, self.f, p.var);
            self.err_as(
                codes::USED_BEFORE_SET,
                site,
                format!("this call uses {name} before it is initialized"),
            );
        }
        // A callback write also appears in the callee's transitive writes.
        // Prefer the diagnostic that identifies the closure in that case.
        if let Some(v) = closure_clash(&parts) {
            let n = var_name(self.b, self.f, v);
            self.err(site, format!("{n} is lent to this call, and a closure it runs uses it too; one of the two writes it"));
            return;
        }
        // A direct call can reach a mutable argument again by name (R10).
        // Reads passed by value have their own check in written_arg.
        if let Some(v) = parts
            .iter()
            .filter(|a| !a.closure && !a.touch.writes.is_empty())
            .find_map(|a| callee.clash(&a.touch))
        {
            let n = var_name(self.b, self.f, v);
            if g.is_some() {
                self.err(
                    site,
                    format!("{n} is lent for writing to a closure that also captures it"),
                );
            } else {
                self.err_as(
                    codes::LENT_TWICE,
                    site,
                    format!("{n} is lent for writing to a function that also accesses it by name"),
                );
            }
            return;
        }
        self.written_arg(site, &callee, args);
        let mut brought = callee.clone();
        parts
            .iter()
            .filter(|p| p.closure)
            .for_each(|p| brought.add(&p.touch));
        if let Some((v, h)) = self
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
            let Arg::Value(Passed(
                _,
                Expr {
                    kind: EK::Pass(p, _, _),
                    ty,
                    ..
                },
            )) = a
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
            Arg::Value(Passed(_, x)) => {
                let touch = self.effects().value(x);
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
    /// Whether a fn value of type `t` takes a fn among its parameters.
    fn takes_fn(&self, t: &Ty) -> bool {
        if let Ty::Mut(t) = t {
            self.takes_fn(t)
        } else if let Ty::Fn(ps, ..) = t {
            ps.iter().any(is_fn)
        } else {
            (self.b.closure(t))
                .and_then(|k| self.b.facts(&k))
                .is_some_and(|f| f.takes_fn)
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

/// A binding becomes available after its first store. A case may also
/// replace file variables initialized above the multitest divider.
fn initializers(b: &Bodies, f: &Func<Ty>) -> BTreeSet<usize> {
    fn stores(f: &Func<Ty>) -> impl Iterator<Item = usize> + '_ {
        f.body.iter().filter_map(|s| {
            let Stmt::Assign(Place::Global(g), _) = s else {
                return None;
            };
            Some(*g)
        })
    }
    if !matches!(f.key, FuncKey::Main | FuncKey::Case) {
        return BTreeSet::new();
    }
    let mut pending: BTreeSet<_> = stores(f).collect();
    if f.key == FuncKey::Case {
        if let Some(main) = b.local(&FuncKey::Main) {
            for g in stores(b.funcs[main]) {
                pending.remove(&g);
            }
        }
    }
    pending
}

/// A closure argument against another argument, including another closure
/// when one may be handed the other (R05.10.4).
fn closure_clash(parts: &[Part]) -> Option<Var> {
    let closures: Vec<&Part> = parts.iter().filter(|p| p.closure).collect();
    for a in parts.iter().filter(|p| !p.closure) {
        if let Some(v) = closures.iter().find_map(|c| c.touch.clash(&a.touch)) {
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

pub(super) fn is_fn(t: &Ty) -> bool {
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
        | EK::Kept(..)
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

pub(super) fn uses_args<'e>(args: &'e [Arg<Ty>], out: &mut Vec<Use<'e>>) {
    for a in args {
        match a {
            Arg::View(p) => out.push(Use::Read(p)),
            Arg::Lend(p) => out.push(Use::Write(p)),
            Arg::Value(Passed(_, x)) => uses_of(x, out),
        }
    }
}
