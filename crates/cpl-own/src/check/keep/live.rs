//! A lent value keeps its sources lent until its last use (R05.7.6). A write to a source is
//! an error once the value borrowing it is used after the write; a walk keeps what it walks
//! lent for its whole body (R05.9.1). A statement's reads come before its writes (R11).
use super::{Keep, Src, Srcs};
use crate::check::conflicts::{uses_args, uses_in, uses_of, Use};
use crate::check::place::{pl, Pl};
use crate::check::{moves_whole, root, Var};
use cpl_base::msg::Msg;
use cpl_diag::codes;
use cpl_ir::ir::{Arg, Expr, Passed, Place, Stmt};
use cpl_ty::ty::Ty;
use std::collections::{BTreeMap, BTreeSet};

/// One value's lifetime sources and the places it freezes. Each source
/// that names storage has at least one place, the whole variable when
/// the projection is unknown. Captures carry a lifetime only (R06.2).
#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Loan {
    pub(super) sources: Srcs,
    places: Vec<Pl>,
}

impl Loan {
    pub(super) fn caller(l: usize) -> Self {
        Self {
            sources: BTreeSet::from([Src::Caller(l)]),
            places: vec![Pl::whole(Var::Local(l))],
        }
    }

    /// Joining branches and writing part of an aggregate both preserve
    /// every place the old or incoming value may still view.
    pub(super) fn merge(&mut self, other: Self) {
        self.sources.extend(other.sources);
        self.places.extend(other.places);
        self.places.sort();
        self.places.dedup();
    }
}

/// What a walk or a lender keeps lent for its body.
pub(super) struct Walk {
    pub(super) at: Vec<Pl>,
    /// A lender's cell rather than a loop.
    pub(super) cell: bool,
    /// A place binding's cell, held across statements; another cell's lend lasts one call,
    /// whose clashes are the lend conflict check's (R05.7.7, R9).
    pub(super) bound: bool,
    /// What of `at` is lent for writing, which the body may not read either (R05.7.7).
    pub(super) writes: Vec<Pl>,
}

/// A write to a source of a lent value, waiting for the value's next use.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Wrote {
    site: u32,
    src: Var,
    at: Pl,
}

/// What one path through a body knows at a point: what each value borrows, the writes its
/// borrowed values have not been used since, and whether the path has returned.
#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Flow {
    missing: super::missing::Missing,
    unequal: BTreeSet<(Var, Var)>,
    uninitialized: BTreeSet<usize>,
    loans: BTreeMap<Var, Loan>,
    fn_vals: BTreeMap<Var, crate::check::reach::Touch>,
    pub(super) pending: BTreeMap<Var, Vec<Wrote>>,
    pub(super) relent: BTreeSet<Var>,
    pub(super) via: BTreeMap<Var, BTreeSet<Var>>,
    pub(super) gone: bool,
}

impl Flow {
    fn end_turn(&mut self, scoped: &[Var]) {
        for v in scoped {
            self.missing.reset(*v);
            self.pending.remove(v);
            self.loans.remove(v);
            self.fn_vals.remove(v);
            self.relent.remove(v);
            self.via.remove(v);
        }
    }
    /// Where two paths meet: a returned path brings nothing.
    pub(super) fn join(self, o: Flow) -> Flow {
        if self.gone {
            return o;
        }
        if o.gone {
            return self;
        }
        let mut f = self;
        f.missing.join(o.missing);
        f.unequal.retain(|pair| o.unequal.contains(pair));
        f.uninitialized.extend(o.uninitialized);
        for (v, loan) in o.loans {
            f.loans.entry(v).or_default().merge(loan);
        }
        for (v, touch) in o.fn_vals {
            f.fn_vals.entry(v).or_default().add(&touch);
        }
        for (v, w) in o.pending {
            let p = f.pending.entry(v).or_default();
            p.extend(w);
            p.sort();
            p.dedup();
        }
        f.relent.extend(o.relent);
        for (v, c) in o.via {
            f.via.entry(v).or_default().extend(c);
        }
        f
    }
}

/// How often each variable is named or bound in `ss`.
pub(super) fn occurrences(b: &crate::check::Bodies, ss: &[&Vec<Stmt<Ty>>]) -> BTreeMap<Var, usize> {
    fn binds(ss: &[Stmt<Ty>], out: &mut BTreeMap<Var, usize>) {
        for s in ss {
            match s {
                Stmt::Walk { body, .. } => binds(body, out),
                Stmt::Let(l, _) => *out.entry(Var::Local(*l)).or_default() += 1,
                Stmt::If(_, a, b) => {
                    binds(a, out);
                    binds(b, out);
                }
                Stmt::Switch(_, arms) => arms.iter().for_each(|a| binds(a, out)),
                Stmt::Loop(a, b, _) => {
                    binds(a, out);
                    binds(b, out);
                }
                Stmt::Region { var, body, .. } => {
                    *out.entry(Var::Local(*var)).or_default() += 1;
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
    let mut out = BTreeMap::new();
    for s in ss {
        binds(s, &mut out);
        let mut uses = Vec::new();
        uses_in(s, &mut uses);
        for u in uses {
            if let Use::Read(p) | Use::Write(p) = u {
                if let Some(v) = root(b, p) {
                    *out.entry(v).or_default() += 1;
                }
            }
        }
    }
    out
}

/// The place of a lender's cell `p[k]`, and its key when that is a literal (R05.8.2).
fn cell(lend: bool, args: &[Arg<Ty>]) -> Option<(&Place<Ty>, Option<i64>)> {
    let (true, [a, Arg::Value(Passed(_, k))]) = (lend, args) else {
        return None;
    };
    let p = match a {
        Arg::View(p) | Arg::Lend(p) => p,
        Arg::Value(Passed(_, e)) => {
            let cpl_ir::ir::EK::Pass(p, true, _) = &e.kind else {
                return None;
            };
            p
        }
    };
    let key = if let cpl_ir::ir::EK::Int(k) = k.kind {
        Some(k)
    } else {
        None
    };
    Some((p, key))
}

fn src_var(s: &Src) -> Option<Var> {
    match s {
        Src::Local(l) | Src::Caller(l) => Some(Var::Local(*l)),
        Src::Global(g) => Some(Var::Global(*g)),
        Src::Temp | Src::Static | Src::Caps(_) => None,
    }
}

impl Keep<'_> {
    pub(super) fn flow(&mut self) -> Flow {
        Flow {
            missing: std::mem::take(&mut self.missing),
            loans: std::mem::take(&mut self.loans),
            unequal: std::mem::take(&mut self.conflicts.ne),
            uninitialized: std::mem::take(&mut self.conflicts.pending),
            fn_vals: std::mem::take(&mut self.conflicts.vals),
            pending: std::mem::take(&mut self.pending),
            relent: std::mem::take(&mut self.relent),
            via: std::mem::take(&mut self.via),
            gone: self.gone,
        }
    }
    pub(super) fn set_flow(&mut self, f: Flow) {
        self.missing = f.missing;
        self.loans = f.loans;
        self.conflicts.ne = f.unequal;
        self.conflicts.pending = f.uninitialized;
        self.conflicts.vals = f.fn_vals;
        self.pending = f.pending;
        self.relent = f.relent;
        self.via = f.via;
        self.gone = f.gone;
    }
    /// Keep each loop exit separate until its destination. A lend may be
    /// handed on across several iterations before a write reaches a read.
    pub(super) fn turns(
        &mut self,
        scoped: &[Var],
        body: &[Stmt<Ty>],
        step: &[Stmt<Ty>],
        item: Option<Var>,
    ) {
        let mut head = self.flow();
        loop {
            self.loops.push(Default::default());
            self.set_flow(head.clone());
            self.inner(body);
            self.resume_continues();
            self.inner(step);
            self.resume_continues();
            let exits = self.loops.pop().unwrap_or_default();
            let mut back = self.flow();
            back.end_turn(scoped);
            // Each yield provides a new item, even when the last one moved.
            if let Some(item) = item {
                back.missing.reset(item);
            }
            let next = head.clone().join(back);
            if next == head {
                if let Some(mut end) = exits.breaks {
                    end.end_turn(scoped);
                    head = head.join(end);
                }
                self.set_flow(head);
                return;
            }
            head = next;
        }
    }
    fn resume_continues(&mut self) {
        if let Some(cont) = self.loops.last_mut().and_then(|x| x.conts.take()) {
            let fallthrough = self.flow();
            self.set_flow(fallthrough.join(cont));
        }
    }
    /// R7 for `p = e`: a whole binding rebinds; a part is written through its binding.
    fn assigned(&mut self, p: &Place<Ty>, e: &Expr<Ty>, uses: &[Use]) {
        let whole = matches!(p, Place::Local(_) | Place::Global(_));
        self.live_uses(uses, e.site);
        self.moved_out(e, e.site);
        let Some(v) = root(self.b, p) else {
            return;
        };
        if whole {
            self.rebind(v, e);
        } else {
            self.used(v);
            self.through(v, e.site);
        }
        self.wrote(pl(self.b, p).unwrap_or(Pl::whole(v)), e.site);
        if whole {
            self.relends(v, uses);
        }
    }
    /// R7 for the uses statement `s` makes itself, not those of the blocks it holds.
    pub(super) fn live<'e>(&mut self, s: &'e Stmt<Ty>) -> Vec<Use<'e>> {
        let mut uses = Vec::new();
        let site = match s {
            Stmt::Assign(p, e) => {
                uses_of(e, &mut uses);
                self.assigned(p, e, &uses);
                return uses;
            }
            Stmt::Let(l, e) => {
                self.reads(e);

                uses_of(e, &mut uses);
                self.live_uses(&uses, e.site);
                if !self.temp(*l) {
                    self.moved_out(e, e.site);
                }
                self.rebind(Var::Local(*l), e);
                self.relends(Var::Local(*l), &uses);
                return uses;
            }
            Stmt::Return(Some(e)) | Stmt::Yield(e) | Stmt::Expr(e) | Stmt::Fact(e) => {
                uses_in(std::slice::from_ref(s), &mut uses);
                e.site
            }
            Stmt::If(c, ..) | Stmt::Switch(c, _) | Stmt::Check { cond: c, .. } => {
                uses_of(c, &mut uses);
                c.site
            }
            Stmt::Region {
                target,
                args,
                site,
                lend,
                ..
            } => {
                // Walking a generator value uses it.
                if let cpl_ir::ir::Target::Value(g) = target {
                    uses_of(g, &mut uses);
                }
                // A cell lent at a literal key writes only that cell (R05.8.2).
                // Two cells of one value are the lend conflict check's question (R05.8.2).
                if let Some((p, k)) = cell(*lend, args) {
                    if let Some(at) = pl(self.b, p) {
                        self.used(at.var);
                        self.through(at.var, *site);
                        match k {
                            Some(k) => self.wrote(at.cell(k), *site),
                            None => self.wrote(at, *site),
                        }
                    }
                    uses_args(&args[1..], &mut uses);
                } else {
                    uses_args(args, &mut uses);
                }
                *site
            }
            Stmt::LendOut(p) => {
                uses.push(Use::Read(p));
                0
            }
            Stmt::Loop(..)
            | Stmt::Walk { .. }
            | Stmt::Return(None)
            | Stmt::Break
            | Stmt::Continue
            | Stmt::Drop(_)
            | Stmt::Event(_) => return uses,
        };
        self.live_uses(&uses, site);
        uses
    }
    fn live_uses(&mut self, uses: &[Use], site: u32) {
        for u in uses {
            if let Use::Read(p) | Use::Write(p) = u {
                if let Some(v) = root(self.b, p) {
                    self.used(v);
                }
            }
        }
        for u in uses {
            match u {
                Use::Write(p) => {
                    if let Some(at) = pl(self.b, p) {
                        self.through(at.var, site);
                        self.wrote(at, site);
                    }
                }
                Use::Call(t) => self.call_effects(Some(t), None, site),
                Use::CallValue(g) => self.call_effects(None, Some(g), site),
                Use::Read(p) => {
                    if let Some(at) = pl(self.b, p) {
                        self.read(at, site);
                    }
                }
            }
        }
    }
    fn call_effects(
        &mut self,
        t: Option<&cpl_ir::ir::Target<Ty>>,
        g: Option<&Expr<Ty>>,
        site: u32,
    ) {
        let touch = self.conflicts.effects().callee_touch(t, g);
        for place in touch.reads.iter().chain(&touch.writes) {
            self.used(place.var);
        }
        for place in touch.writes {
            let log = self.b.log.at(&self.f.name);
            let callee = t
                .and_then(|t| self.b.direct(t))
                .and_then(|k| self.b.facts(&k))
                .map(|f| f.name.clone());
            cpl_base::ev!(
                log,
                Own,
                Debug,
                "call.wrote",
                var = self.name(place.var),
                callee = callee.unwrap_or_default()
            );
            self.via_fn = true;
            self.wrote(place, site);
            self.via_fn = false;
        }
    }
    /// A value moved out of a whole variable that owns it ends what borrows it (R05.7.6).
    pub(super) fn moved_out(&mut self, e: &Expr<Ty>, site: u32) {
        // A lending fn value that borrows nothing lends from itself: it owns heap captures, so
        // it only moves (R05.10.16) and a copy of it ends what it lends.
        let owning_fn = matches!(e.kind, cpl_ir::ir::EK::Copy(_)) && self.lends_fn(&e.ty);
        if self.b.plain(&e.ty) && !owning_fn {
            return;
        }
        if let Some(v) = moves_whole(self.b, e).filter(|v| !self.loans.contains_key(v)) {
            self.moves.insert(site);
            self.wrote(Pl::whole(v), site);
        }
    }
    /// An indexed read and a lender at a literal key freeze only that cell (R05.8.2).
    fn cut_cell(&self, places: &mut [Pl], args: &[Arg<Ty>]) {
        let Some((p, Some(k))) = cell(true, args) else {
            return;
        };
        let Some(at) = pl(self.b, p) else { return };
        for q in places {
            if *q == at {
                *q = at.clone().cell(k);
            }
        }
    }
    /// The places a value borrowing `srcs` views, from the places its making names: a field
    /// of a source is apart from the source's other fields (R05.8.1).
    fn views_of(&self, srcs: &Srcs, named: &[&Place<Ty>]) -> Vec<Pl> {
        let pls: Vec<Pl> = named.iter().filter_map(|p| pl(self.b, p)).collect();
        let mut out = Vec::new();
        for v in srcs.iter().filter_map(src_var) {
            let direct: Vec<Pl> = pls.iter().filter(|q| q.var == v).cloned().collect();
            let through: Vec<Pl> = (pls.iter())
                .filter_map(|q| self.loans.get(&q.var))
                .flat_map(|loan| &loan.places)
                .filter(|q| q.var == v)
                .cloned()
                .collect();
            if direct.is_empty() && through.is_empty() {
                out.push(Pl::whole(v));
            } else {
                out.extend(direct.into_iter().chain(through));
            }
        }
        out
    }
    pub(super) fn loan(&self, e: &Expr<Ty>, uses: &[Use]) -> Loan {
        let sources = self.value(e);
        if sources.is_empty() {
            return Loan::default();
        }
        let named: Vec<&Place<Ty>> = (uses.iter())
            .filter_map(|u| match u {
                Use::Read(p) | Use::Write(p) => Some(*p),
                Use::Call(_) | Use::CallValue(_) => None,
            })
            .collect();
        let mut places = self.views_of(&sources, &named);
        if let cpl_ir::ir::EK::Call(cpl_ir::ir::Target::Fn(f), args, _) = &e.kind {
            if self.b.d.reads_key(f.decl) {
                self.cut_cell(&mut places, args);
            }
        }
        Loan { sources, places }
    }
    /// The variables named only within `ss`: a loop body's own, which no turn passes on.
    pub(super) fn scoped(&self, ss: &[&Vec<Stmt<Ty>>]) -> Vec<Var> {
        (occurrences(self.b, ss).into_iter())
            .filter(|(v, n)| self.seen.get(v) == Some(n))
            .map(|(v, _)| v)
            .collect()
    }
    pub(super) fn loan_from_args(&self, sources: Srcs, lend: bool, args: &[Arg<Ty>]) -> Loan {
        let places = self.walked(&sources, lend, args);
        Loan { sources, places }
    }
    /// The places a walk with arguments `args` keeps lent for its body.
    pub(super) fn walked(&self, srcs: &Srcs, lend: bool, args: &[Arg<Ty>]) -> Vec<Pl> {
        let mut named = Vec::new();
        for a in args {
            match a {
                Arg::View(p) | Arg::Lend(p) => named.push(p),
                Arg::Value(Passed(_, x)) => named.extend(crate::check::named(x)),
            }
        }
        let mut out = self.views_of(srcs, &named);
        if lend {
            self.cut_cell(&mut out, args);
        }
        out
    }
    /// A use of `h`: every write to its sources since it was set was too early.
    fn used(&mut self, h: Var) {
        let Some(w) = self.pending.remove(&h).and_then(|w| w.first().cloned()) else {
            return;
        };
        let field = w.at.fields().next().is_some();
        let how = if self.moves.contains(&w.site) && !field {
            "moved"
        } else {
            "written"
        };
        let place = self.place_name(&w.at);
        let h = if self.temp_var(h) {
            "the earlier expression".to_string()
        } else {
            self.name(h)
        };
        let site = if w.site == 0 { self.near } else { w.site };
        let mut m = Msg::verdict(
            codes::USED_WHILE_LENT,
            format!(
                "{place} is {how} here, but {h} borrows it and is used after; use {h} first or write a `.clone()`"
            ),
        );
        if field {
            m.help = Some(format!(
                "to give {h} what {place} holds and leave {place} empty, make {h} from it with `.take()`"
            ));
        }
        let read = (self.read_at.get(&w.at)).filter(|&&r| r != site);
        if let Some(at) = read.and_then(|&r| self.f.sites.get(r as usize)) {
            m.labels
                .push((at.clone(), format!("{h} borrows {place} here")));
        }
        let at = self.f.sites.get(site as usize).cloned();
        let m = at.map_or(m.clone(), |at| Msg::at(at, m));
        if !self.errors.contains(&m) {
            self.errors.push(m);
        }
    }
    /// How a message names place `at`: a field of `self` by the field alone, as a method
    /// body writes it.
    fn place_name(&self, at: &Pl) -> String {
        let base = self.name(at.var);
        let mut t = match at.var {
            Var::Local(l) => self.f.locals.get(l).cloned(),
            Var::Global(_) => None,
        };
        let mut parts = Vec::new();
        for i in at.fields() {
            let mut u = t.take();
            while let Some(Ty::Mut(x) | Ty::Lends(x)) = u {
                u = Some(*x);
            }
            let Some(Ty::Struct(s, ..)) = u else { break };
            let Some((n, ft)) = self.b.d.fields(s).get(i) else {
                break;
            };
            parts.push(self.b.d.text(*n).to_string());
            t = Some(ft.clone());
        }
        if parts.is_empty() {
            return base;
        }
        match base.trim_matches('`') {
            "self" => format!("`{}`", parts.join(".")),
            b => format!("`{b}.{}`", parts.join(".")),
        }
    }
    /// Records where `e` reads each place it puts in its value.
    fn reads(&mut self, e: &Expr<Ty>) {
        let mut out = Vec::new();
        crate::check::read_sites(e, &mut out);
        for (p, site) in out {
            if let Some(q) = pl(self.b, p) {
                self.read_at.insert(q, site);
            }
        }
    }
    /// A named read lend is immutable (R05.3.8). Lowering spills an inline
    /// range view before lending it to a mut parameter. That call writes
    /// the view's backing places (R07.1.5).
    fn through(&mut self, v: Var, site: u32) {
        if self.temp_var(v) {
            let Var::Local(l) = v else { return };
            let Ty::Struct(id, ..) = self.f.locals[l] else {
                return;
            };
            let Some(loan) = self.loans.get(&v) else {
                return;
            };
            if self.b.d.index_view(id) {
                for place in loan.places.clone() {
                    self.wrote(place, site);
                }
            }
        } else if self.relent.contains(&v) {
            let m = format!(
                "{} holds a lent value and owns nothing, so it can't be written through; bind a `.clone()` to own a copy",
                self.name(v)
            );
            self.err_as(codes::MUT_OF_IMMUTABLE, site, m);
        }
    }
    /// A write to `at`: wrong inside a walk of it or a place binding's cell, and pending for
    /// every value borrowing it.
    fn wrote(&mut self, at: Pl, site: u32) {
        let v = at.var;
        let walk = (self.walks.iter())
            .filter(|w| !w.cell || w.bound)
            .find(|w| w.at.iter().any(|q| q.overlaps(&at)));
        if let Some(w) = walk {
            let m = match w.cell {
                true => format!(
                    "{} is lent to the cell this is inside; it can't change while that cell is in use",
                    self.name(v)
                ),
                false => format!(
                    "{} is lent to the loop this is in; it can't change while the loop walks it",
                    self.name(v)
                ),
            };
            self.lent_err(site, m);
            return;
        }
        let holders: Vec<Var> = (self.loans.iter())
            // R11 saves owned operands before a later write. An operand
            // bound to a read lend still needs its source on subsequent use.
            .filter(
                |(h, _)| !matches!(h, Var::Local(l) if self.temp(*l) && !self.relent.contains(h)),
            )
            // A closure uses its captures in place at each call, so it holds no lend (R06.2).
            .filter(|(h, _)| !self.closure(**h))
            // A holder of closures uses their captures at each use, so a call writing one through
            // them writes between uses (R05.10.14).
            .filter(|(h, _)| !(self.via_fn && self.holds_fns(**h)))
            .filter(|(h, loan)| {
                let direct = loan.places.iter().any(|q| q.overlaps(&at));
                // A write through a lender's cell writes what a value re-lent from it borrows.
                let relent = self.via.get(h).is_some_and(|c| c.contains(&v));
                **h != v && (direct || relent)
            })
            .map(|(h, _)| *h)
            .collect();
        if !holders.is_empty() {
            let log = self.b.log.at(&self.f.name);
            let names: Vec<String> = holders.iter().map(|h| self.name(*h)).collect();
            cpl_base::ev!(
                log,
                Own,
                Debug,
                "wrote",
                var = self.name(v),
                holders = names.join(" ")
            );
        }
        for h in holders {
            let p = self.pending.entry(h).or_default();
            if !p.iter().any(|w| w.site == site && w.src == v) {
                p.push(Wrote {
                    site,
                    src: v,
                    at: at.clone(),
                });
            }
        }
    }
    /// `v` was just bound from an expression reading `uses`: the lender cells it re-lends
    /// (R05.3.6), directly or through values that re-lend them.
    fn relends(&mut self, v: Var, uses: &[Use]) {
        self.pending.remove(&v);
        let mut cells = BTreeSet::new();
        for u in uses {
            let Use::Read(p) = u else { continue };
            let Some(r) = root(self.b, p) else { continue };
            if self.cells.contains_key(&r) {
                cells.insert(r);
            }
            cells.extend(self.via.get(&r).into_iter().flatten().copied());
        }
        if cells.is_empty() {
            self.via.remove(&v);
            return;
        }
        let log = self.b.log.at(&self.f.name);
        let names: Vec<String> = cells.iter().map(|c| self.name(*c)).collect();
        cpl_base::ev!(
            log,
            Own,
            Debug,
            "relend",
            var = self.name(v),
            cells = names.join(" ")
        );
        self.via.insert(v, cells);
    }
    /// Whether `v` holds a fn value.
    fn holds_fns(&self, v: Var) -> bool {
        let ty = match v {
            Var::Local(l) => self.f.locals.get(l),
            Var::Global(g) => self.b.global(g),
        };
        ty.is_some_and(|t| self.b.has_fn(t))
    }
    fn closure(&self, v: Var) -> bool {
        let ty = match v {
            Var::Local(l) => self.f.locals.get(l),
            Var::Global(g) => self.b.global(g),
        };
        matches!(ty, Some(Ty::Fn(..) | Ty::Clo(_)))
    }
    /// A read of `at`: wrong inside a walk or cell that lends it for writing (R05.7.7).
    fn read(&mut self, at: Pl, site: u32) {
        let walk = (self.walks.iter()).find(|w| w.writes.iter().any(|q| q.overlaps(&at)));
        let Some(w) = walk else {
            return;
        };
        let what = if w.cell { "cell" } else { "loop" };
        let m = format!(
            "{} is lent for writing to the {what} this is in; it can't be read until that ends",
            self.name(at.var)
        );
        self.lent_err(site, m);
    }
    fn lent_err(&mut self, site: u32, m: String) {
        self.err_as(codes::USED_WHILE_LENT, site, m)
    }
    pub(super) fn err_as(&mut self, code: cpl_diag::Code, site: u32, m: String) {
        let site = if site == 0 { self.near } else { site };
        let m = Msg::verdict(code, m);
        let at = self.f.sites.get(site as usize).cloned();
        let m = at.map_or(m.clone(), |at| Msg::at(at, m));
        if !self.errors.contains(&m) {
            self.errors.push(m);
        }
    }
}
