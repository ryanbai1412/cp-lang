//! Contract 8's event points, placed on instance IR after the link step.
use cpl_next_decls::modules::PROGRAM;
use cpl_next_decls::views::{Items, Names};
use cpl_next_ir::ids::SourceId;
use cpl_next_ir::ir::*;
use cpl_next_ir::prog::{CTy, InstKey, Program};
use std::collections::{BTreeSet, HashMap, HashSet};

/// The fns of the user's file that `insts` are instances of: where event points report entering
/// and leaving, and whose parameters and results trace instances show (contract 8).
pub(crate) fn program_fns(
    names: &dyn Names,
    items: &dyn Items,
    insts: &[Func<CTy>],
) -> HashSet<cpl_next_ir::ty::FnId> {
    let fns = insts.iter().filter_map(|f| match &f.key {
        FuncKey::Decl(id) | FuncKey::Ctx(id, _) => Some(*id),
        _ => None,
    });
    fns.filter(|f| names.of_program(items.f(*f).module)) // entry rule (Rtrace.2)
        .collect()
}

/// Contract 8: event points, placed on instance IR after the link step, only when asked for.
/// They are not in generic IR and are not uses for ownership. Reported here: entering and
/// leaving a fn of the user's file, and each write the user's file makes to one of its
/// top-level bindings. A value an event shows is the text the `trace` role's fn that link
/// picked for its type writes for it (`Program::shown`); a type with none shows nothing.
pub fn add_events(p: &mut Program, names: &dyn Names, items: &dyn Items) {
    let mine = program_fns(names, items, &p.insts);
    let rows = p.global_rows.clone();
    let shows = Shows {
        rows: &rows,
        mine: &mine,
        index: &p.index,
        shown: &p.shown,
    };
    for (i, f) in p.insts.iter_mut().enumerate() {
        let body = std::mem::take(&mut f.body);
        let mut locals = std::mem::take(&mut f.locals);
        f.body = place(&shows, i, f, body, &mut locals);
        f.locals = locals;
        guard_held_calls(&mut f.body);
    }
    crate::hand_events(p);
}

/// Before each call through a fn value, a check that no trace is showing a value: a trace calls
/// no code a value holds, and shows `<holds a fn>` for it (Rtrace.9).
fn guard_held_calls(b: &mut Vec<Stmt<CTy>>) {
    for st in b.iter_mut() {
        match st {
            Stmt::If(_, x, y) | Stmt::Loop(x, y, _) => {
                guard_held_calls(x);
                guard_held_calls(y);
            }
            Stmt::Switch(_, arms) => arms.iter_mut().for_each(guard_held_calls),
            Stmt::Region { body, .. } => guard_held_calls(body),
            _ => {}
        }
    }
    for st in std::mem::take(b) {
        if let Stmt::Let(_, e) | Stmt::Assign(_, e) | Stmt::Expr(e) = &st {
            if let EK::CallValue(_, _, site) = e.kind {
                let bool_of = |kind| Expr {
                    kind,
                    ty: CTy::Bool,
                    site,
                };
                let showing = bool_of(EK::Intr(Intr::Showing, vec![], site));
                b.push(Stmt::Check {
                    kind: CheckKind::HeldCall,
                    cond: bool_of(EK::Intr(Intr::Not, vec![Arg::Value(showing)], site)),
                    msg: "a trace calls no fn a value holds".into(),
                    site,
                });
            }
        }
        b.push(st);
    }
}

/// The instances each instance's events call, which `add_events` places after ownership: link
/// hands them the domain sizes they need with the rest (`thread_values`).
pub(crate) fn shown_by(p: &Program, mine: &HashSet<cpl_next_ir::ty::FnId>) -> Vec<BTreeSet<usize>> {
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
                &place(&shows, i, f, f.body.clone(), &mut f.locals.clone()),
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
) -> Vec<Stmt<CTy>> {
    let func = i as u32;
    let user = match &f.key {
        FuncKey::Decl(id) | FuncKey::Ctx(id, _) => shows.mine.contains(id) && f.region.is_none(),
        _ => false,
    };
    let mut placer = Placer {
        shows,
        sites: &f.sites,
        locals,
        user,
        func,
    };
    let mut body = placer.block(body);
    if user {
        let args = (f.params[f.n_captures..].iter())
            .filter_map(|(l, _)| shows.of(&placer.locals[*l], Place::Local(*l)))
            .collect();
        body.insert(0, point(EventKind::Enter, func, 0, args));
        if f.ret == CTy::Unit {
            body.push(point(EventKind::Exit, func, 0, vec![]));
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
    mine: &'a HashSet<cpl_next_ir::ty::FnId>,
    index: &'a HashMap<InstKey, usize>,
    shown: &'a HashMap<CTy, InstKey>,
}

impl Shows<'_> {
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
    sites: &'a [SourceId],
    locals: &'a mut Vec<CTy>,
    user: bool,
    func: u32,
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
                    out.push(point(EventKind::Exit, func, 0, vec![]));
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
