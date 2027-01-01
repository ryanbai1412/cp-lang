//! `last`: a copy of a variable's whole storage at its last read becomes a move, where each
//! run of the block that copies sets the variable first and nothing outside that stretch names
//! it but a drop (ownership-v2 design, p1.7.6 rule 2). In the entry, a top-level slot no other
//! fn names is one of its variables.
use crate::borrow::{any_expr, retain};
use cpl_ir::ir::*;
use cpl_ir::prog::CTy;
use std::collections::{BTreeMap, BTreeSet};

/// What makes a place a variable `last` may move: its type holds storage, and it is a local
/// that is not a param, or (in the entry) a top-level slot no other fn names.
pub(crate) struct Vars<'a> {
    pub plain: &'a dyn Fn(&CTy) -> bool,
    pub globals: Option<(&'a [CTy], &'a BTreeSet<usize>)>,
}

/// A variable: a local (`false`) or a top-level slot (`true`).
type Key = (bool, usize);

pub(crate) fn last(f: &mut Func<CTy>, v: &Vars) {
    let params: Vec<usize> = f.params.iter().map(|(l, _)| *l).collect();
    let locals = f.locals.clone();
    let var = |p: &Place<CTy>| {
        matches!(p, Place::Local(l) if !params.contains(l) && !(v.plain)(&locals[*l]))
            || matches!(p, Place::Global(g) if v.globals.is_some_and(|(ts, named)| {
                !named.contains(g) && !(v.plain)(&ts[*g])
            }))
    };
    let total = mentions(&f.body);
    block(&mut f.body, &total, &var);
}

fn block(b: &mut [Stmt<CTy>], total: &BTreeMap<Key, usize>, var: &dyn Fn(&Place<CTy>) -> bool) {
    for k in 0..b.len() {
        let Some(v) = copied(&b[k], var) else {
            continue;
        };
        let Some(j) = (0..k).rev().find(|&j| sets(&b[j], &v)) else {
            continue;
        };
        let Some(at) = key(&v) else { continue };
        let mut held = |e: &Expr<CTy>| matches!(&e.kind, EK::AddrOf(p) | EK::Lent(p) if key(root(p)) == Some(at));
        if mentions(&b[j..=k]).get(&at) != total.get(&at) || any_expr(&b[j..=k], &mut held) {
            continue;
        }
        if let Stmt::Let(_, e) = &mut b[k] {
            e.kind = EK::Move(v);
        }
    }
    for s in b {
        match s {
            Stmt::Walk { gen, .. } => match *gen {},
            Stmt::If(_, x, y) | Stmt::Loop(x, y, _) => {
                block(x, total, var);
                block(y, total, var);
            }
            Stmt::Switch(_, arms) => arms.iter_mut().for_each(|a| block(a, total, var)),
            Stmt::Region { body, .. } => block(body, total, var),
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

/// The variable `s` binds a copy of, whole.
fn copied(s: &Stmt<CTy>, var: &dyn Fn(&Place<CTy>) -> bool) -> Option<Place<CTy>> {
    let Stmt::Let(
        _,
        Expr {
            kind: EK::Copy(p), ..
        },
    ) = s
    else {
        return None;
    };
    var(p).then(|| p.clone())
}

/// Whether `s` sets all of `v`.
fn sets(s: &Stmt<CTy>, v: &Place<CTy>) -> bool {
    matches!(s, Stmt::Let(x, _) if Place::Local(*x) == *v)
        || matches!(s, Stmt::Assign(p, _) if p == v)
}

/// How many places of `b` each variable roots, drops aside.
fn mentions(b: &[Stmt<CTy>]) -> BTreeMap<Key, usize> {
    let mut b = b.to_vec();
    retain(&mut b, &|s| !matches!(s, Stmt::Drop(_)));
    let mut n = BTreeMap::new();
    visit_places(&mut b, &mut |p| {
        if let Some(k) = key(root(p)) {
            *n.entry(k).or_default() += 1;
        }
    });
    n
}

fn key(p: &Place<CTy>) -> Option<Key> {
    match p {
        Place::Walked(gen, ..) => match *gen {},
        Place::Local(l) => Some((false, *l)),
        Place::Global(g) => Some((true, *g)),
        Place::Named(_)
        | Place::Field(..)
        | Place::Variant(..)
        | Place::Deref(_)
        | Place::Slot(..)
        | Place::Through(_) => None,
    }
}

pub(crate) fn root(p: &Place<CTy>) -> &Place<CTy> {
    match p {
        Place::Walked(gen, ..) => match *gen {},
        Place::Field(b, _)
        | Place::Variant(b, _)
        | Place::Deref(b)
        | Place::Slot(b, _)
        | Place::Through(b) => root(b),
        Place::Local(_) | Place::Global(_) | Place::Named(_) => p,
    }
}
