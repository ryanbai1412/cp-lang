//! Contract 8's event points, placed on instance IR after the link step.
use cpl_base::ids::{SourceId, PROGRAM};
use cpl_ir::ir::*;
use cpl_ir::prog::{CTy, InstKey, Program};
use std::collections::{BTreeMap, BTreeSet};

/// The fns of the user's file that `insts` are instances of: where event points report entering
/// and leaving, and whose parameters and results trace instances show (contract 8).
pub(crate) fn program_fns(
    d: &dyn crate::LinkInputs,
    insts: &[Func<CTy>],
) -> BTreeSet<cpl_ty::ty::FnId> {
    let fns = insts.iter().filter_map(|f| match &f.key {
        FuncKey::Decl(id) | FuncKey::Ctx(id, _) => Some(*id),
        _ => None,
    });
    fns.filter(|f| d.of_program(*f)) // entry rule (Rtrace.2)
        .collect()
}

/// Contract 8: event points, placed on instance IR after the link step, only when asked for.
/// They are not in generic IR and are not uses for ownership. Reported here: entering and
/// leaving a fn of the user's file, and each write the user's file makes to one of its
/// top-level bindings. A value an event shows is the text the `trace` role's fn that link
/// picked for its type writes for it (`Program::shown`); a type with none shows nothing.
pub fn add_events(p: &mut Program, d: &dyn crate::LinkInputs) {
    let mine = program_fns(d, &p.insts);
    let rows = p.global_rows.clone();
    let shows = Shows {
        rows: &rows,
        mine: &mine,
        index: &p.index,
        shown: &p.shown,
    };
    let mut declarations = BTreeMap::new();
    for (i, f) in p.insts.iter_mut().enumerate() {
        let body = std::mem::take(&mut f.body);
        let mut locals = std::mem::take(&mut f.locals);
        // Entry, parameter bindings and implicit returns belong to the
        // declaration. Site zero stays reserved for code without a location.
        let mut entry = 0;
        if let Some(id) = shows.user_fn(f) {
            entry = f.sites.len() as Site;
            let origin = *declarations.entry(id).or_insert_with(|| {
                p.origins.push(d.fn_span(id));
                p.origins.len() as u32
            });
            f.sites.push(p.origins[origin as usize - 1].clone());
            f.origins.push(origin);
        }
        f.body = place(&shows, i, f, body, &mut locals, entry);
        f.locals = locals;
    }
    crate::values::hand_events(p);
}

/// The instances each instance's events call, which `add_events` places after ownership: link
/// hands them the domain sizes they need with the rest (`thread_values`).
pub(crate) fn shown_by(p: &Program, mine: &BTreeSet<cpl_ty::ty::FnId>) -> Vec<BTreeSet<usize>> {
    let shows = Shows {
        rows: &p.global_rows,
        mine,
        index: &p.index,
        shown: &p.shown,
    };
    fn called(b: &[Stmt<CTy>], out: &mut BTreeSet<usize>) {
        for s in b {
            match s {
                Stmt::Event(ev) => out.extend(ev.vals.iter().filter_map(|v| match &v.kind {
                    EK::Call(Target::Inst(j), _, _) => Some(*j),
                    _ => None,
                })),
                Stmt::If(_, a, b2) | Stmt::Loop(a, b2, _) => {
                    called(a, out);
                    called(b2, out);
                }
                Stmt::Switch(_, arms) => arms.iter().for_each(|a| called(a, out)),
                Stmt::Region { body, .. } => called(body, out),
                _ => {}
            }
        }
    }
    (p.insts.iter().enumerate())
        .map(|(i, f)| {
            let mut out = BTreeSet::new();
            called(
                &place(&shows, i, f, f.body.clone(), &mut f.locals.clone(), 0),
                &mut out,
            );
            out
        })
        .collect()
}

/// `body`, instance `i`'s, with its event points; `locals` is its locals, which a returned
/// value's local is added to.
fn place(
    shows: &Shows,
    i: usize,
    f: &Func<CTy>,
    body: Vec<Stmt<CTy>>,
    locals: &mut Vec<CTy>,
    entry: Site,
) -> Vec<Stmt<CTy>> {
    let func = i as u32;
    let user = shows.user_fn(f).is_some();
    let mut placer = Placer {
        shows,
        f,
        sites: &f.sites,
        locals,
        user,
        func,
        entry,
    };
    let mut body = placer.block(body);
    if user {
        let args = (f.params[f.n_captures..].iter())
            .filter_map(|(l, _)| shows.of(&placer.locals[*l], Place::Local(*l)))
            .collect();
        let named = (f.params[f.n_captures..].iter()).filter_map(|(l, _)| placer.bound(*l, entry));
        let bound: Vec<_> = named.collect();
        body.splice(
            0..0,
            [point(EventKind::Enter, func, entry, args)]
                .into_iter()
                .chain(bound),
        );
        if f.ret == CTy::Unit {
            body.push(point(EventKind::Exit, func, entry, vec![]));
        }
    }
    body
}

fn point(kind: EventKind, func: u32, site: Site, vals: Vec<Expr<CTy>>) -> Stmt<CTy> {
    Stmt::Event(EventPoint {
        kind,
        func,
        site,
        vals,
    })
}

struct Shows<'a> {
    /// Each global's name and top-levelness (`Program::global_rows`).
    rows: &'a [GlobalRow],
    /// The user's fns (`program_fns`).
    mine: &'a BTreeSet<cpl_ty::ty::FnId>,
    index: &'a BTreeMap<InstKey, usize>,
    shown: &'a BTreeMap<CTy, InstKey>,
}

impl Shows<'_> {
    fn user_fn(&self, f: &Func<CTy>) -> Option<cpl_ty::ty::FnId> {
        match &f.key {
            FuncKey::Decl(id) | FuncKey::Ctx(id, _)
                if self.mine.contains(id) && f.region.is_none() =>
            {
                Some(*id)
            }
            _ => None,
        }
    }

    /// The call that shows a copy of the value at `at`, of type `t`, when link made one for `t`.
    fn of(&self, t: &CTy, at: Place) -> Option<Expr<CTy>> {
        let i = *self.index.get(self.shown.get(t.unlent())?)?;
        // A result ownership keeps lent is a pointer: the event shows what it points at.
        let at = match t {
            CTy::Lent(_) => Place::Through(Box::new(at)),
            _ => at,
        };
        let x = Expr {
            site: 0,
            kind: EK::Copy(at),
            ty: t.unlent().clone(),
        };
        Some(Expr {
            site: 0,
            kind: EK::Call(Target::Inst(i), vec![Arg::Value(x)], 0),
            ty: CTy::Unit,
        })
    }
}

struct Placer<'a> {
    shows: &'a Shows<'a>,
    f: &'a Func<CTy>,
    sites: &'a [SourceId],
    locals: &'a mut Vec<CTy>,
    user: bool,
    func: u32,
    entry: Site,
}

impl Placer<'_> {
    fn block(&mut self, b: Vec<Stmt<CTy>>) -> Vec<Stmt<CTy>> {
        let func = self.func;
        let mut out = Vec::new();
        for s in b {
            match s {
                // The result is kept in a local first, so the event shows the value returned
                // without computing it twice.
                Stmt::Return(Some(e)) if self.user => {
                    let (site, t, ty) = (e.site, self.locals.len(), e.ty.clone());
                    match self.shows.of(&ty, Place::Local(t)) {
                        Some(v) => {
                            self.locals.push(ty.clone());
                            out.push(Stmt::Let(t, e));
                            out.push(point(EventKind::Exit, func, site, vec![v]));
                            let kind = EK::Copy(Place::Local(t));
                            out.push(Stmt::Return(Some(Expr { site: 0, kind, ty })));
                        }
                        None => {
                            out.push(point(EventKind::Exit, func, site, vec![]));
                            out.push(Stmt::Return(Some(e)));
                        }
                    }
                }
                Stmt::Return(None) if self.user => {
                    out.push(point(EventKind::Exit, func, self.entry, vec![]));
                    out.push(Stmt::Return(None));
                }
                Stmt::Assign(Place::Global(g), e) => {
                    let global = self.shows.rows.get(g);
                    let (ty, site) = (e.ty.clone(), e.site);
                    out.push(Stmt::Assign(Place::Global(g), e));
                    let mine = site != 0
                        && (self.sites.get(site as usize))
                            .is_some_and(|at| &*at.item.module == PROGRAM); // entry rule (Rtrace.2)
                    match global {
                        Some(x) if x.top && mine && !x.temp => {
                            let kind = EventKind::Write {
                                global: g as u32,
                                shown: x.name.as_str().into(),
                            };
                            let now = self.shows.of(&ty, Place::Global(g));
                            out.push(point(kind, func, site, now.into_iter().collect()));
                        }
                        _ => {}
                    }
                }
                Stmt::Let(l, e) => out.extend(self.with_bound(l, e.site, Stmt::Let(l, e))),
                Stmt::Assign(Place::Local(l), e) => {
                    out.extend(self.with_bound(l, e.site, Stmt::Assign(Place::Local(l), e)))
                }
                Stmt::If(c, a, b2) => {
                    let (a, b2) = (self.block(a), self.block(b2));
                    out.push(Stmt::If(c, a, b2));
                }
                Stmt::Loop(a, b2, s) => {
                    let (a, b2) = (self.block(a), self.block(b2));
                    out.push(Stmt::Loop(a, b2, s));
                }
                Stmt::Switch(c, arms) => {
                    let arms = arms.into_iter().map(|a| self.block(a)).collect();
                    out.push(Stmt::Switch(c, arms));
                }
                Stmt::Region {
                    target,
                    args,
                    var,
                    lend,
                    bound,
                    body,
                    site,
                    body_site,
                } => {
                    let body = self.block(body);
                    out.push(Stmt::Region {
                        target,
                        args,
                        var,
                        lend,
                        bound,
                        body,
                        site,
                        body_site,
                    });
                }
                other => out.push(other),
            }
        }
        out
    }
}

impl Placer<'_> {
    /// `s`, which binds local `l`, then the event showing it. A binding declared before the
    /// lend that hands it out holds nothing yet, and the hand-off moves on a value its binding
    /// inside the lend already showed: neither shows.
    fn with_bound(&self, l: usize, site: Site, s: Stmt<CTy>) -> impl Iterator<Item = Stmt<CTy>> {
        let quiet = matches!(&s, Stmt::Let(_, e) if holds_nothing(e))
            || matches!(&s, Stmt::Assign(_, e) if self.handed(l, e));
        let shown = (!quiet).then(|| self.bound(l, site)).flatten();
        [s].into_iter().chain(shown)
    }
    /// Whether `l = e` hands a binding on out of a lend's region (`hand_on`): `e` reads another
    /// local of `l`'s name, which only the hand-off writes, as the inner one shadows `l`.
    fn handed(&self, l: usize, e: &Expr<CTy>) -> bool {
        let (EK::Copy(Place::Local(m)) | EK::Move(Place::Local(m))) = &e.kind else {
            return false;
        };
        *m != l && named(self.f, l) && named(self.f, *m) && self.f.names[l] == self.f.names[*m]
    }
    /// The event showing what named local `l` of a fn of the user's file holds once bound.
    fn bound(&self, l: usize, site: Site) -> Option<Stmt<CTy>> {
        if !self.user || !named(self.f, l) {
            return None;
        }
        let v = self.shows.of(&self.locals[l], Place::Local(l))?;
        let shown = self.f.names[l].as_str().into();
        let kind = EventKind::Bind {
            local: l as u32,
            shown,
        };
        Some(point(kind, self.func, site, vec![v]))
    }
}

/// Whether `e` makes a value of its type holding nothing (`Unset`), which no trace shows.
fn holds_nothing(e: &Expr<CTy>) -> bool {
    matches!(&e.kind, EK::Intr(i, _, _) if i.untyped())
}

/// Whether `f`'s local `l` is a binding the program names, not one the compiler made.
pub(crate) fn named(f: &Func<CTy>, l: usize) -> bool {
    !f.temps.get(l).copied().unwrap_or(true) && f.names.get(l).is_some_and(|n| !n.is_empty())
}
