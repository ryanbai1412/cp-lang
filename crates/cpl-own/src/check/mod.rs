//! `own::check` (plan/next/design/ownership.md §3a): a body checked once where it is written,
//! its callees read through their signatures only (decisions 755, 763, 766). A type parameter
//! is a heap value unless bound `Copy` (R05.2.4), so a generic body's errors are its own.
use crate::generic::Bodies;
use cpl_base::msg::Msg;
use cpl_ir::ir::{Arg, Expr, Func, Mode, Place, Stmt, Target, EK};
use cpl_ty::ty::Ty;

mod conflicts;
mod keep;
mod moves;
mod unequal;
pub(crate) use conflicts::{reach, takes_fn, Reach};
pub(crate) use keep::globals_named;

/// The ownership errors of body `i` of `b`.
pub(crate) fn body(b: &Bodies, i: usize) -> Vec<Msg> {
    b.enter(i);
    let mut w = moves::Moves::new(b, i);
    w.run();
    let mut k = keep::Keep::new(b, i);
    k.run();
    w.errors
        .into_iter()
        .chain(k.errors)
        .chain(conflicts(b, i))
        .collect()
}

/// Whether lambda body `i` returns a value borrowing its captures, its read parameters or
/// top-level state (R05.10.18).
pub(crate) fn returns_lent(b: &Bodies, i: usize) -> bool {
    b.enter(i);
    let mut k = keep::Keep::new(b, i);
    k.run();
    k.returns_lent
}

/// The conflicts closures bring to the calls of body `i` (R05.10.4, R05.10.14).
pub(crate) fn conflicts(b: &Bodies, i: usize) -> Vec<Msg> {
    let mut c = conflicts::Conflicts::new(b, i);
    c.run();
    c.errors
}

/// What a message calls variable `v` of body `f`.
fn var_name(b: &Bodies, f: &Func<Ty>, v: Var) -> String {
    match v {
        Var::Local(l) => format!("`{}`", f.names.get(l).cloned().unwrap_or_default()),
        Var::Global(g) => match b.row(g) {
            Some(r) => format!("`{}`", r.name),
            None => "top-level state".to_string(),
        },
    }
}

/// A variable a body can own: one of its locals, or a global the file body declares.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Var {
    Local(usize),
    Global(usize),
}

/// The variable a place starts at, when it starts at one.
fn root(b: &Bodies, p: &Place<Ty>) -> Option<Var> {
    match p {
        Place::Local(l) => Some(Var::Local(*l)),
        Place::Global(g) => Some(Var::Global(*g)),
        Place::Named(n) => b.named(n).map(Var::Global),
        Place::Field(p, _)
        | Place::Walked(_, p, _)
        | Place::Variant(p, _)
        | Place::Deref(p)
        | Place::Slot(p, _)
        | Place::Through(p) => root(b, p),
    }
}

/// How a call takes each argument, by its callee's signature; `Read` where it can't say.
fn modes(b: &Bodies, t: &Target<Ty>) -> Vec<Mode> {
    match t {
        Target::Fn(r) => b.d.modes(r.decl),
        Target::Trait { tr, method, .. } => b.d.trait_modes(*tr, *method),
        Target::Case | Target::Inst(_) | Target::Value(_) => Vec::new(),
    }
}

/// How an intrinsic takes each of its `n` arguments: it owns those it stores (R05.2.2).
fn intr_modes(i: cpl_ty::intr::Intr, n: usize) -> Vec<Mode> {
    (0..n)
        .map(|k| {
            if i.keeps().contains(&k) {
                Mode::Own
            } else {
                Mode::Read
            }
        })
        .collect()
}

/// The places an expression names, outside the calls it makes.
/// The places `e` reads into the value it makes, each with the site that reads it.
fn read_sites<'e>(e: &'e Expr<Ty>, out: &mut Vec<(&'e Place<Ty>, u32)>) {
    match &e.kind {
        EK::WalkBuild { each, .. } => read_sites(each, out),
        EK::MakeStruct(xs) | EK::MakeClosure(xs) => xs.iter().for_each(|x| read_sites(x, out)),
        EK::Copy(p) | EK::Move(p) | EK::Pass(p, ..) | EK::AddrOf(p) | EK::Lent(p) | EK::Tag(p) => {
            out.push((p, e.site))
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
        | EK::CallValue(..)
        | EK::Inject(_)
        | EK::Widen(_)
        | EK::MakeUnion(..)
        | EK::Intr(..)
        | EK::Call(..) => {}
    }
}

fn named(e: &Expr<Ty>) -> Vec<&Place<Ty>> {
    match &e.kind {
        EK::MakeClosure(xs) => xs.iter().flat_map(named).collect(),
        EK::CallValue(f, ..) => named(f),
        EK::Copy(p) | EK::Move(p) | EK::Pass(p, ..) | EK::AddrOf(p) | EK::Lent(p) | EK::Tag(p) => {
            vec![p]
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
        | EK::MakeStruct(_)
        | EK::WalkBuild { .. }
        | EK::Inject(_)
        | EK::Widen(_)
        | EK::MakeUnion(..)
        | EK::Intr(..)
        | EK::Call(..) => Vec::new(),
    }
}

/// The sub-expressions an expression moves into its value, and the arguments it passes. A
/// closure's captures are read here, except a `move` closure's, which it takes over (R05.10.15).
fn parts(e: &Expr<Ty>) -> (Vec<&Expr<Ty>>, &[Arg<Ty>]) {
    match &e.kind {
        EK::WalkBuild { each, .. } => (vec![&**each], &[]),
        EK::MakeStruct(xs) => (xs.iter().collect(), &[]),
        EK::MakeClosure(xs) => (
            xs.iter()
                .filter(|x| matches!(x.kind, EK::Move(_)))
                .collect(),
            &[],
        ),
        EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => (vec![&**x], &[]),
        EK::Intr(_, args, _) | EK::Call(_, args, _) => (Vec::new(), args),
        EK::CallValue(_, args, _) => (Vec::new(), args),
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
        | EK::Tag(_) => (Vec::new(), &[]),
    }
}

/// Statements a walk enters: the blocks of a compound statement.
fn is_compound(s: &Stmt<Ty>) -> bool {
    matches!(
        s,
        Stmt::If(..) | Stmt::Loop(..) | Stmt::Switch(..) | Stmt::Region { .. }
    )
}

/// The variable evaluating `e` moves, when `e` is one whole: `x`, not `x.f` or a view of `x`.
fn moves_whole(b: &Bodies, e: &Expr<Ty>) -> Option<Var> {
    let (EK::Copy(p) | EK::Move(p) | EK::Pass(p, false, _)) = &e.kind else {
        return None;
    };
    whole(b, p)
}

/// The variable place `p` is all of: `x`, not `x.f` or a cell of `x`.
fn whole(b: &Bodies, p: &Place<Ty>) -> Option<Var> {
    match p {
        Place::Local(_) | Place::Global(_) | Place::Named(_) => root(b, p),
        Place::Field(..)
        | Place::Walked(..)
        | Place::Variant(..)
        | Place::Deref(_)
        | Place::Slot(..)
        | Place::Through(_) => None,
    }
}

/// What a walk has moved, each with the expression that moved it.
type Moved = std::collections::BTreeMap<Var, u32>;

/// A loop's two destinations. Breaks reach the following statement, continues
/// reach the step. Lenders introduce neither destination.
#[derive(Default)]
struct Exits<S> {
    breaks: Option<S>,
    conts: Option<S>,
}

impl<S> Exits<S> {
    fn record(&mut self, brk: bool, state: S, join: impl FnOnce(S, S) -> S) {
        let out = if brk {
            &mut self.breaks
        } else {
            &mut self.conts
        };
        *out = Some(match out.take() {
            Some(old) => join(old, state),
            None => state,
        });
    }
}
