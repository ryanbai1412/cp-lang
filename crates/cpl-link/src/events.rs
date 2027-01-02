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

/// A body without an entry point can only report writes at user sites.
/// Skip library bodies before copying them for the needs fixpoint.
pub(crate) fn observes(trace: &crate::Trace, f: &Func<CTy>) -> bool {
    trace.entry(f).is_some() || f.sites.iter().any(|at| &*at.item.module == PROGRAM)
}

/// Place event calls with the caller's numbering. During needs analysis
/// only the keys matter. After ownership the caller also supplies sizes.
pub(crate) fn place_one(
    trace: &crate::Trace,
    rows: &[GlobalRow],
    f: &mut Func<CTy>,
    call: &mut dyn FnMut(&InstKey, &mut Vec<Arg<CTy>>) -> usize,
) {
    let entry = trace.entry(f);
    let mut shows = Shows {
        rows,
        shown: trace.shown(),
        call,
    };
    let site = entry.map_or(0, |(_, origin)| {
        let at = f.sites.len() as Site;
        f.sites.push(origin.clone());
        f.origins.push(0);
        at
    });
    let body = std::mem::take(&mut f.body);
    let mut locals = std::mem::take(&mut f.locals);
    f.body = place(&mut shows, entry.is_some(), f, body, &mut locals, site);
    f.locals = locals;
}

/// The local event point has no program number until its caller is assembled.
pub fn number_events(body: &mut [Stmt<CTy>], index: usize) {
    for s in body {
        match s {
            Stmt::Event(e) => e.func = index as u32,
            Stmt::If(_, a, b) | Stmt::Loop(a, b, _) => {
                number_events(a, index);
                number_events(b, index);
            }
            Stmt::Switch(_, arms) => arms.iter_mut().for_each(|a| number_events(a, index)),
            Stmt::Region { body, .. } => number_events(body, index),
            Stmt::Walk { gen, .. } => match *gen {},
            Stmt::Let(..)
            | Stmt::Assign(..)
            | Stmt::Expr(..)
            | Stmt::Break
            | Stmt::Continue
            | Stmt::Return(..)
            | Stmt::Check { .. }
            | Stmt::Yield(..)
            | Stmt::LendOut(..)
            | Stmt::Drop(..)
            | Stmt::Fact(..) => {}
        }
    }
}

/// Number declaration origins in program order, once per declaration.
pub fn entry_origins(p: &mut Program) {
    let Some(trace) = &p.trace else { return };
    let mut declarations = BTreeMap::new();
    for f in &mut p.insts {
        if let Some((id, at)) = trace.entry(f) {
            let origin = *declarations.entry(id).or_insert_with(|| {
                p.origins.push(at.clone());
                p.origins.len() as u32
            });
            f.origins.push(origin);
        }
    }
}

/// Show user declarations and top-level writes. Place points after ownership so
/// observing a value does not make it live in the source program.
fn place(
    shows: &mut Shows,
    user: bool,
    f: &Func<CTy>,
    body: Vec<Stmt<CTy>>,
    locals: &mut Vec<CTy>,
    entry: Site,
) -> Vec<Stmt<CTy>> {
    let mut placer = Placer {
        shows,
        f,
        sites: &f.sites,
        locals,
        user,
        entry,
    };
    let mut body = placer.block(body);
    if user {
        let args = (f.params[f.n_captures..].iter())
            .filter_map(|(l, _)| placer.shows.of(&placer.locals[*l], Place::Local(*l)))
            .collect();
        let named = (f.params[f.n_captures..].iter()).filter_map(|(l, _)| placer.bound(*l, entry));
        let bound: Vec<_> = named.collect();
        body.splice(
            0..0,
            [point(EventKind::Enter, entry, args)]
                .into_iter()
                .chain(bound),
        );
        if f.ret == CTy::Unit {
            body.push(point(EventKind::Exit, entry, vec![]));
        }
    }
    body
}

fn point(kind: EventKind, site: Site, vals: Vec<Expr<CTy>>) -> Stmt<CTy> {
    Stmt::Event(EventPoint {
        kind,
        func: 0,
        site,
        vals,
    })
}

struct Shows<'a> {
    /// Each global's name and top-levelness (`Program::global_rows`).
    rows: &'a [GlobalRow],
    call: &'a mut dyn FnMut(&InstKey, &mut Vec<Arg<CTy>>) -> usize,
    shown: &'a BTreeMap<CTy, InstKey>,
}

impl Shows<'_> {
    /// The call that shows a copy of the value at `at`, of type `t`, when link made one for `t`.
    fn of(&mut self, t: &CTy, at: Place) -> Option<Expr<CTy>> {
        let key = self.shown.get(t.unlent())?;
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
        let mut args = vec![Arg::Value(x)];
        let i = (self.call)(key, &mut args);
        Some(Expr {
            site: 0,
            kind: EK::Call(Target::Inst(i), args, 0),
            ty: CTy::Unit,
        })
    }
}

struct Placer<'a, 's> {
    shows: &'a mut Shows<'s>,
    f: &'a Func<CTy>,
    sites: &'a [SourceId],
    locals: &'a mut Vec<CTy>,
    user: bool,
    entry: Site,
}

impl Placer<'_, '_> {
    fn block(&mut self, b: Vec<Stmt<CTy>>) -> Vec<Stmt<CTy>> {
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
                            out.push(point(EventKind::Exit, site, vec![v]));
                            let kind = EK::Copy(Place::Local(t));
                            out.push(Stmt::Return(Some(Expr { site: 0, kind, ty })));
                        }
                        None => {
                            out.push(point(EventKind::Exit, site, vec![]));
                            out.push(Stmt::Return(Some(e)));
                        }
                    }
                }
                Stmt::Return(None) if self.user => {
                    out.push(point(EventKind::Exit, self.entry, vec![]));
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
                            out.push(point(kind, site, now.into_iter().collect()));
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

impl Placer<'_, '_> {
    /// `s`, which binds local `l`, then the event showing it. A binding declared before the
    /// lend that hands it out holds nothing yet, and the hand-off moves on a value its binding
    /// inside the lend already showed: neither shows.
    fn with_bound(
        &mut self,
        l: usize,
        site: Site,
        s: Stmt<CTy>,
    ) -> impl Iterator<Item = Stmt<CTy>> {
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
    fn bound(&mut self, l: usize, site: Site) -> Option<Stmt<CTy>> {
        if !self.user || !named(self.f, l) {
            return None;
        }
        let v = self.shows.of(&self.locals[l], Place::Local(l))?;
        let shown = self.f.names[l].as_str().into();
        let kind = EventKind::Bind {
            local: l as u32,
            shown,
        };
        Some(point(kind, site, vec![v]))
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
