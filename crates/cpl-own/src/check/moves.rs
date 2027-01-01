//! Use after move (R05.5): an owned heap local read whole into a binding, a field or a `var`
//! parameter is gone until assigned again; reading it before then is an error.
use super::{intr_modes, is_compound, modes, moves_whole, named, parts, root, whole, Moved, Var};
use crate::generic::Bodies;
use cpl_base::msg::Msg;
use cpl_ir::ir::{Arg, Expr, Func, Hands, Mode, Place, Stmt, EK};
use cpl_ty::ty::Ty;
use std::collections::BTreeSet;

use super::Exits;

pub(super) struct Moves<'a> {
    b: &'a Bodies<'a>,
    f: &'a Func<Ty>,
    /// Whether the body is the file body, which owns the top-level bindings.
    main: bool,
    moved: Moved,
    /// Moved locals of which only this field path moved: their other fields stay readable.
    partial: std::collections::BTreeMap<Var, Vec<usize>>,
    /// Locals the body never owns: lent parameters, captures, lent loop items.
    lent: BTreeSet<usize>,
    /// No path reaches the statement being walked: it follows a `return`, `break` or
    /// `continue`.
    dead: bool,
    loops: Vec<Exits<Moved>>,
    /// The last expression walked that has a place in the source, for one that has none.
    near: u32,
    /// Off while a loop's body is walked to its fixpoint, so each error is said once.
    report: bool,
    pub(super) errors: Vec<Msg>,
    /// What the fn values each variable holds reach when called.
    fx: super::conflicts::Conflicts<'a>,
    caps: std::collections::BTreeMap<Var, BTreeSet<Var>>,
    /// (fn value, what it reaches, where that moved): an error if the fn value is used again.
    pending: Vec<(Var, Var, u32)>,
    /// Temps lowering saved a copied variable in, each standing for that variable.
    alias: std::collections::BTreeMap<usize, Var>,
    /// The file body's top-level bindings, each with the statement that first assigns it: one
    /// first assigned inside a loop is bound afresh each time round, as a local's `let` is.
    first: std::collections::BTreeMap<Var, &'a Stmt<Ty>>,
}

impl<'a> Moves<'a> {
    pub(super) fn new(b: &'a Bodies<'a>, i: usize) -> Self {
        let f = b.funcs[i];
        // Only a `var` parameter is owned by the body; the others, captures included, are lent.
        let lent = (f.params.iter().enumerate())
            .filter(|&(k, &(_, m))| k < f.n_captures || m != Mode::Own)
            .map(|(_, &(l, _))| l)
            .collect();
        Moves {
            fx: super::conflicts::Conflicts::new(b, i),
            caps: Default::default(),
            pending: Vec::new(),
            alias: Default::default(),
            first: Default::default(),
            b,
            f,
            main: i == b.main(),
            moved: Moved::new(),
            partial: Default::default(),
            lent,
            dead: false,
            loops: Vec::new(),
            near: 0,
            report: true,
            errors: Vec::new(),
        }
    }
    pub(super) fn run(&mut self) {
        let f = self.f;
        if self.main {
            let mut all = Vec::new();
            each_stmt(&f.body, &mut all);
            for s in all {
                if let Some(v) = self.global_set(s) {
                    self.first.entry(v).or_insert(s);
                }
            }
        }
        self.block(&f.body);
    }
    /// Whether moving `v` ends it: an owned heap value with a name. A fn reads top-level
    /// state lent (R05.11.1); only the file body owns it.
    /// The variable `v` stands for: itself, or what a temp holding its copy saved.
    fn source(&self, v: Var) -> Var {
        match v {
            Var::Local(l) => self.alias.get(&l).copied().unwrap_or(v),
            Var::Global(_) => v,
        }
    }
    /// The top-level binding `s` assigns whole, if any.
    fn global_set(&self, s: &Stmt<Ty>) -> Option<Var> {
        let Stmt::Assign(p @ Place::Global(_), _) = s else {
            return None;
        };
        root(self.b, p)
    }
    fn movable(&self, v: Var) -> bool {
        match v {
            Var::Local(l) => {
                !self.f.temps.get(l).copied().unwrap_or(true)
                    && !self.lent.contains(&l)
                    && self.b.stores(&self.f.locals[l])
            }
            Var::Global(g) => {
                self.main
                    && self.b.row(g).is_some_and(|r| !r.temp)
                    && self.b.global(g).is_some_and(|t| self.b.stores(t))
            }
        }
    }
    fn block(&mut self, b: &[Stmt<Ty>]) {
        for s in b {
            if self.dead {
                return;
            }
            self.stmt(s);
        }
    }
    /// `let l = e`. A temp lowering saved a passed operand in reads it for the call (R11), as
    /// the operand would. One holding a copied variable stands for it and moves it only when
    /// the temp moves, so a tuple built for a read parameter lends what it wraps (R05.7.11).
    fn bind(&mut self, l: usize, e: &Expr<Ty>) {
        if self.f.temps.get(l).copied().unwrap_or(false) {
            if let EK::Pass(..) = &e.kind {
                return self.expr(e);
            }
            if let EK::Copy(p) = &e.kind {
                if let Some(v) = whole(self.b, p) {
                    self.expr(e);
                    self.alias.insert(l, v);
                    return;
                }
            }
        }
        self.take(e);
        self.moved.remove(&Var::Local(l));
        self.partial.remove(&Var::Local(l));
        self.held(Var::Local(l), e);
    }
    fn stmt(&mut self, s: &Stmt<Ty>) {
        match s {
            Stmt::Walk { body, .. } => self.lp(body, &[], None),
            Stmt::Let(l, e) => self.bind(*l, e),
            Stmt::Assign(p, e) => {
                self.take(e);
                match p {
                    Place::Local(_) | Place::Global(_) | Place::Named(_) => {
                        if let Place::Local(l) = p {
                            self.alias.remove(l);
                        }
                        if let Some(v) = root(self.b, p) {
                            self.moved.remove(&v);
                            self.partial.remove(&v);
                            self.held(v, e);
                        }
                    }
                    Place::Field(..) if self.refills(p) => {}
                    Place::Field(..)
                    | Place::Walked(..)
                    | Place::Variant(..)
                    | Place::Deref(_)
                    | Place::Slot(..)
                    | Place::Through(_) => self.read(p, e.site),
                }
            }
            Stmt::Return(e) => {
                if let Some(e) = e {
                    self.take(e);
                }
                self.dead = true;
            }
            Stmt::Break | Stmt::Continue => self.exit(matches!(s, Stmt::Break)),
            // A lent item borrows its fields for one turn, just like a
            // record passed to a read parameter (R05.9.2).
            Stmt::Yield(e) if matches!(self.f.region, Some((Hands::Lent, _))) => self.lent(e),
            Stmt::Yield(e) | Stmt::Expr(e) | Stmt::Fact(e) => self.expr(e),
            Stmt::If(c, a, b) => {
                self.expr(c);
                self.branches(&[a, b]);
            }
            Stmt::Switch(c, arms) => {
                self.expr(c);
                let arms: Vec<&Vec<Stmt<Ty>>> = arms.iter().collect();
                self.branches(&arms);
            }
            Stmt::Loop(body, step, _) => self.lp(body, step, None),
            Stmt::Region {
                target,
                args,
                body,
                var,
                lend,
                site,
                ..
            } => {
                for a in args {
                    self.arg(a, *site);
                }
                // A lender's cell, a `yields lends` walk's item and a steered one are lent:
                // using one moves nothing.
                let walk = (self.b.decl_of(target)).filter(|f| self.b.d.generator(*f));
                let lent_item =
                    walk.is_some_and(|f| self.b.d.declares_lends(f) || self.b.d.steers(f));
                if *lend || lent_item {
                    self.lent.insert(*var);
                }
                let var = &Var::Local(*var);
                // A generator's body runs per item; a place's (`with c in at(..)`) runs once.
                if walk.is_some() {
                    self.lp(body, &[], Some(*var));
                } else {
                    self.moved.remove(var);
                    self.block(body);
                }
            }
            Stmt::Check { .. } | Stmt::LendOut(_) | Stmt::Drop(_) | Stmt::Event(_) => {
                debug_assert!(!is_compound(s))
            }
        }
    }
    fn exit(&mut self, brk: bool) {
        if let Some(x) = self.loops.last_mut() {
            x.record(brk, std::mem::take(&mut self.moved), |mut a, b| {
                a.extend(b);
                a
            });
        }
        self.dead = true;
    }
    /// Each branch starts from the same state; after them, a local is gone if a branch that
    /// goes on moved it.
    fn branches(&mut self, arms: &[&Vec<Stmt<Ty>>]) {
        let start = self.moved.clone();
        let start_partial = self.partial.clone();
        let mut out: Option<Moved> = None;
        let mut went = Vec::new();
        for a in arms {
            self.moved = start.clone();
            self.partial = start_partial.clone();
            self.dead = false;
            self.block(a);
            if !self.dead {
                went.push((self.moved.clone(), self.partial.clone()));
                let out = out.get_or_insert_with(Moved::new);
                for (&v, &at) in &self.moved {
                    out.entry(v).or_insert(at);
                }
            }
        }
        self.dead = out.is_none();
        self.moved = out.unwrap_or_default();
        // A path counts as the only part moved when every arm that moved the local moved it.
        self.partial = (self.moved.keys())
            .filter_map(|v| {
                let mut qs = (went.iter())
                    .filter(|(m, _)| m.contains_key(v))
                    .map(|(_, p)| p.get(v));
                let q = qs.next()??;
                qs.all(|x| x == Some(q)).then(|| (*v, q.clone()))
            })
            .collect();
    }
    /// A loop's body runs again with what its runs moved, until that settles; then once
    /// more, reporting. A local the body binds, `item` included, is fresh each run.
    fn lp(&mut self, body: &[Stmt<Ty>], step: &[Stmt<Ty>], item: Option<Var>) {
        let mut fresh = BTreeSet::new();
        binds(body, &mut fresh);
        fresh.extend(item);
        let mut inner = Vec::new();
        each_stmt(body, &mut inner);
        for s in inner {
            let v = self.global_set(s);
            fresh.extend(v.filter(|v| self.first.get(v).is_some_and(|f| std::ptr::eq(*f, s))));
        }
        let report = std::mem::replace(&mut self.report, false);
        let start_partial = self.partial.clone();
        let mut head = self.moved.clone();
        self.loops.push(Exits::default());
        loop {
            self.run_once(body, step, &head, &fresh);
            let mut next = head.clone();
            let conts = self
                .loops
                .last_mut()
                .and_then(|x| x.conts.take())
                .unwrap_or_default();
            let ran = if self.dead {
                Moved::new()
            } else {
                self.moved.clone()
            };
            for (v, at) in ran.into_iter().chain(conts) {
                next.entry(v).or_insert(at);
            }
            if next.keys().eq(head.keys()) {
                break;
            }
            head = next;
        }
        self.report = report;
        self.run_once(body, step, &head, &fresh);
        let exits = self.loops.pop().unwrap_or_default();
        self.dead = false;
        self.moved = head;
        for (v, at) in exits.breaks.unwrap_or_default() {
            self.moved.entry(v).or_insert(at);
        }
        // A path the loop moved counts as the whole local: its runs may move different ones.
        self.partial = start_partial;
        self.partial.retain(|v, _| self.moved.contains_key(v));
    }
    fn run_once(
        &mut self,
        body: &[Stmt<Ty>],
        step: &[Stmt<Ty>],
        head: &Moved,
        fresh: &BTreeSet<Var>,
    ) {
        self.moved = (head.iter())
            .filter(|(v, _)| !fresh.contains(v))
            .map(|(&v, &at)| (v, at))
            .collect();
        self.dead = false;
        self.block(body);
        if let Some(conts) = self.loops.last_mut().and_then(|x| x.conts.take()) {
            self.dead = false;
            self.moved.extend(conts);
        }
        self.block(step);
    }
    /// `e` evaluated into a binding, a field or out of the fn: a whole owned local moves.
    fn take(&mut self, e: &Expr<Ty>) {
        self.expr(e);
        let v = moves_whole(self.b, e).map(|v| self.source(v));
        if let Some(v) = v.filter(|&v| self.movable(v)) {
            let at = if e.site == 0 { self.near } else { e.site };
            let log = self.b.log.at(&self.f.name);
            cpl_base::ev!(
                log,
                Own,
                Debug,
                "move",
                var = super::var_name(self.b, self.f, v),
                site = at
            );
            self.moved.insert(v, at);
            self.partial.remove(&v);
            self.captured(v, at);
        }
    }
    /// Place `p` passed whole to a `var` parameter: an owned local moves, as `take` does.
    fn take_place(&mut self, p: &Place<Ty>, site: u32) {
        let v = whole(self.b, p).map(|v| self.source(v));
        if let Some(v) = v.filter(|&v| self.movable(v)) {
            let at = if site == 0 { self.near } else { site };
            let log = self.b.log.at(&self.f.name);
            cpl_base::ev!(
                log,
                Own,
                Debug,
                "move",
                var = super::var_name(self.b, self.f, v),
                site = at
            );
            self.moved.insert(v, at);
            self.partial.remove(&v);
            self.captured(v, at);
        }
    }
    /// Field path `p` of an owned local taken into a struct field: the path moves, and the
    /// local is gone as a whole until refilled, while its other fields stay readable.
    fn take_path(&mut self, p: &Place<Ty>, ty: &Ty, site: u32) {
        let Some((v, path)) = field_path(self.b, p) else {
            return;
        };
        let v = self.source(v);
        if path.is_empty() || !self.b.stores(ty) || !self.movable(v) || self.moved.contains_key(&v)
        {
            return;
        }
        let at = if site == 0 { self.near } else { site };
        let log = self.b.log.at(&self.f.name);
        cpl_base::ev!(
            log,
            Own,
            Debug,
            "move path",
            var = super::var_name(self.b, self.f, v),
            site = at
        );
        self.moved.insert(v, at);
        self.partial.insert(v, path);
    }
    /// `p` is a field path disjoint from the only path of `v` that moved.
    fn apart(&self, p: &Place<Ty>, v: Var) -> bool {
        let (Some(q), Some((_, pp))) = (self.partial.get(&v), field_path(self.b, p)) else {
            return false;
        };
        let n = q.len().min(pp.len());
        q[..n] != pp[..n]
    }
    /// Assigning `p` refills the only path of its local that moved.
    fn refills(&mut self, p: &Place<Ty>) -> bool {
        let Some((v, path)) = field_path(self.b, p) else {
            return false;
        };
        let v = self.source(v);
        if self.partial.get(&v) != Some(&path) {
            return false;
        }
        self.partial.remove(&v);
        self.moved.remove(&v);
        true
    }
    fn expr(&mut self, e: &Expr<Ty>) {
        if e.site != 0 {
            self.near = e.site;
        }
        for p in named(e) {
            self.read(p, e.site);
        }
        let (subs, args) = parts(e);
        for x in subs {
            self.take(x);
            if let EK::Copy(p) | EK::Move(p) | EK::Pass(p, false, _) = &x.kind {
                self.take_path(p, &x.ty, x.site);
            }
        }
        let ms = if let EK::Call(t, ..) = &e.kind {
            modes(self.b, t)
        } else if let EK::Intr(i, args, _) = &e.kind {
            intr_modes(*i, args.len())
        } else {
            Vec::new()
        };
        for (k, a) in args.iter().enumerate() {
            if let (Arg::Value(x), Some(Mode::Own)) = (a, ms.get(k)) {
                self.take(x);
                if let EK::Pass(p, true, _) = &x.kind {
                    self.take_place(p, x.site);
                }
            } else if let (Arg::Value(x), Some(Mode::Read)) = (a, ms.get(k)) {
                self.lent(x);
            } else if let (Arg::View(p), Some(Mode::Own)) = (a, ms.get(k)) {
                self.read(p, e.site);
                self.take_place(p, e.site);
            } else {
                self.arg(a, e.site);
            }
        }
    }
    /// A wrapper built only for a loan lends its contents too (R05.7.2).
    fn lent(&mut self, x: &Expr<Ty>) {
        let wraps = matches!(
            x.kind,
            EK::MakeStruct(_) | EK::Inject(_) | EK::Widen(_) | EK::MakeUnion(..)
        );
        if !wraps {
            return self.expr(x);
        }
        if x.site != 0 {
            self.near = x.site;
        }
        for p in named(x) {
            self.read(p, x.site);
        }
        parts(x).0.into_iter().for_each(|s| self.lent(s));
    }
    /// `v` now holds `e`: what calling it reaches is `e`'s.
    fn held(&mut self, v: Var, e: &Expr<Ty>) {
        let mut r = self.fx.reach(e);
        r.remove(&v);
        self.pending.retain(|&(c, ..)| c != v);
        match r.is_empty() {
            true => self.caps.remove(&v),
            false => self.caps.insert(v, r),
        };
    }
    /// `v` moved at `at`: each fn value reaching it may no longer be used.
    fn captured(&mut self, v: Var, at: u32) {
        let by: Vec<Var> = (self.caps.iter())
            .filter(|(_, r)| r.contains(&v))
            .map(|(c, _)| *c)
            .collect();
        for c in by {
            if !self.pending.contains(&(c, v, at)) {
                self.pending.push((c, v, at));
            }
        }
    }
    /// Fn value `c` is used: a value it reaches that moved is E0607, said where it moved.
    fn used(&mut self, c: Var, site: u32) {
        let (hit, rest): (Vec<_>, Vec<_>) = self.pending.drain(..).partition(|p| p.0 == c);
        self.pending = rest;
        if !self.report {
            return;
        }
        for (_, v, at) in hit {
            let (n, bn) = (
                super::var_name(self.b, self.f, v),
                super::var_name(self.b, self.f, c),
            );
            let log = self.b.log.at(&self.f.name);
            cpl_base::ev!(
                log,
                Own,
                Debug,
                "conflict.captured",
                var = n.as_str(),
                by = bn.as_str(),
                site = at
            );
            let mut m = Msg::verdict(
                cpl_diag::codes::MOVED_WHILE_CAPTURED,
                format!("{n} is moved here while {bn}, which uses it, is still used"),
            );
            let site = if site == 0 { self.near } else { site };
            if let Some(u) = self.f.sites.get(site as usize) {
                m.labels.push((u.clone(), format!("{bn} is used here")));
            }
            let at = self.f.sites.get(at as usize).cloned();
            self.errors.push(at.map_or(m.clone(), |at| Msg::at(at, m)));
        }
    }
    fn arg(&mut self, a: &Arg<Ty>, site: u32) {
        match a {
            Arg::Value(x) => self.expr(x),
            Arg::View(p) | Arg::Lend(p) => self.read(p, site),
        }
    }
    fn read(&mut self, p: &Place<Ty>, site: u32) {
        let Some(v) = root(self.b, p).map(|v| self.source(v)) else {
            return;
        };
        self.used(v, site);
        if self.moved.contains_key(&v) && self.apart(p, v) {
            return;
        }
        let Some(moved_at) = self.moved.remove(&v) else {
            return;
        };
        self.partial.remove(&v);
        if !self.report {
            return;
        }
        let name = match v {
            Var::Local(l) => self.f.names.get(l).cloned(),
            Var::Global(g) => self.b.row(g).map(|r| r.name.clone()),
        };
        let name = name.unwrap_or_default();
        let site = if site == 0 { self.near } else { site };
        let mut m = Msg::verdict(
            cpl_diag::codes::USE_AFTER_MOVE,
            format!("`{name}` is used here after it was moved"),
        );
        let ty = match v {
            Var::Local(l) => self.f.locals.get(l),
            Var::Global(g) => self.b.global(g),
        };
        // Fn values have no `Clone` (R05.10.16).
        m.help = Some(if matches!(ty, Some(Ty::Fn(..) | Ty::Clo(_))) {
            "a closure that owns its heap captures only moves; make a second closure, or capture without `move` to lend them".to_string()
        } else {
            format!("write `{name}.clone()` where it moved to keep both")
        });
        if let Some(at) = self
            .f
            .sites
            .get(moved_at as usize)
            .filter(|_| moved_at != site)
        {
            m.labels.push((at.clone(), format!("`{name}` moved here")));
        }
        let at = self.f.sites.get(site as usize).cloned();
        self.errors.push(at.map_or(m.clone(), |at| Msg::at(at, m)));
    }
}

/// Each statement of `b`, in nested blocks too, in order.
fn each_stmt<'s>(b: &'s [Stmt<Ty>], out: &mut Vec<&'s Stmt<Ty>>) {
    for s in b {
        out.push(s);
        match s {
            Stmt::Walk { body, .. } => each_stmt(body, out),
            Stmt::If(_, a, b) | Stmt::Loop(a, b, _) => {
                each_stmt(a, out);
                each_stmt(b, out);
            }
            Stmt::Switch(_, arms) => arms.iter().for_each(|a| each_stmt(a, out)),
            Stmt::Region { body, .. } => each_stmt(body, out),
            Stmt::Let(..)
            | Stmt::Assign(..)
            | Stmt::Expr(_)
            | Stmt::Break
            | Stmt::Continue
            | Stmt::Return(_)
            | Stmt::Check { .. }
            | Stmt::Yield(_)
            | Stmt::LendOut(_)
            | Stmt::Drop(_)
            | Stmt::Event(_)
            | Stmt::Fact(_) => {}
        }
    }
}

/// The locals `b` binds, in nested blocks too.
fn binds(b: &[Stmt<Ty>], out: &mut BTreeSet<Var>) {
    for s in b {
        match s {
            Stmt::Walk { body, .. } => binds(body, out),
            Stmt::Let(l, _) => {
                out.insert(Var::Local(*l));
            }
            Stmt::If(_, a, b) | Stmt::Loop(a, b, _) => {
                binds(a, out);
                binds(b, out);
            }
            Stmt::Switch(_, arms) => arms.iter().for_each(|a| binds(a, out)),
            Stmt::Region { body, var, .. } => {
                out.insert(Var::Local(*var));
                binds(body, out);
            }
            Stmt::Assign(..)
            | Stmt::Expr(_)
            | Stmt::Break
            | Stmt::Continue
            | Stmt::Return(_)
            | Stmt::Check { .. }
            | Stmt::Yield(_)
            | Stmt::LendOut(_)
            | Stmt::Drop(_)
            | Stmt::Event(_)
            | Stmt::Fact(_) => {}
        }
    }
}

/// `p` as a variable and the field indices under it, outermost first: `a.f.g` is `(a, [f, g])`.
fn field_path(b: &Bodies, p: &Place<Ty>) -> Option<(Var, Vec<usize>)> {
    match p {
        Place::Field(inner, k) => {
            let (v, mut path) = field_path(b, inner)?;
            path.push(*k);
            Some((v, path))
        }
        Place::Local(_) | Place::Global(_) | Place::Named(_) => Some((root(b, p)?, Vec::new())),
        Place::Variant(..)
        | Place::Deref(_)
        | Place::Slot(..)
        | Place::Through(_)
        | Place::Walked(..) => None,
    }
}
