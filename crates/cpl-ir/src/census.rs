//! What a linked fn's code does that costs at run time (signals.md 7a, "Generated code"):
//! heap copies, moves, drops, bounds and other checks, allocations, and calls left uninlined.
//! Counted on any linked IR; `cpl-dev code` counts optimized IR, what the backends run.
use crate::ir::{Arg, CheckKind, Expr, Func, Intr, Place, Stmt, Target, EK};
use crate::prog::{CTy, Program};
use std::collections::BTreeSet;

mod made;
pub use made::{made, Made, Root, Use};

/// One fn's counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Census {
    /// Deep copies each time it runs: reads of a value that holds storage, copied, and calls of
    /// `Clone.clone` on one.
    pub copies: u32,
    /// Those of `copies` the source asked for: the calls of `Clone.clone`. The rest are copies the
    /// compiler made where the source wrote none.
    pub clones: u32,
    pub moves: u32,
    pub drops: u32,
    /// Checks a `bounds` build turns off: a position or key in its domain.
    pub bounds: u32,
    /// Every other check: asserts, ranges, reads, unwraps.
    pub checks: u32,
    /// Raw storage made.
    pub allocs: u32,
    /// Calls of a fn, a fn value, a generator or a lender, left in the code.
    pub calls: u32,
}

/// `f`'s counts, `p` saying which types hold storage and `clones` which instances are the
/// explicit deep copy (`Clone.clone`).
pub fn of(f: &Func<CTy>, p: &Program, clones: &BTreeSet<usize>) -> Census {
    let mut c = Census::default();
    stmts(&f.body, &Count { p, clones, f }, &mut c);
    c
}

struct Count<'a> {
    f: &'a Func<CTy>,
    p: &'a Program,
    clones: &'a BTreeSet<usize>,
}

fn stmts(b: &[Stmt<CTy>], k: &Count, c: &mut Census) {
    for s in b {
        match s {
            Stmt::Let(l, e) | Stmt::Assign(Place::Local(l), e) if k.f.is_lent(*l) => {
                borrowed(e, k, c);
            }
            Stmt::Let(_, e)
            | Stmt::Assign(_, e)
            | Stmt::Expr(e)
            | Stmt::Yield(e)
            | Stmt::Fact(e) => expr(e, k, c),
            Stmt::If(e, t, f) => {
                expr(e, k, c);
                stmts(t, k, c);
                stmts(f, k, c);
            }
            Stmt::Loop(body, step, _) => {
                stmts(body, k, c);
                stmts(step, k, c);
            }
            Stmt::Switch(e, arms) => {
                expr(e, k, c);
                arms.iter().for_each(|a| stmts(a, k, c));
            }
            Stmt::Return(e) => e.iter().for_each(|e| expr(e, k, c)),
            Stmt::Walk { gen, .. } => match *gen {},
            Stmt::Check { kind, cond, .. } => {
                match kind {
                    CheckKind::Domain | CheckKind::Key => c.bounds += 1,
                    CheckKind::Assert
                    | CheckKind::RangeStore
                    | CheckKind::ReadRange
                    | CheckKind::Unwrap
                    | CheckKind::CppOnly
                    | CheckKind::Todo
                    | CheckKind::Untyped => c.checks += 1,
                }
                expr(cond, k, c);
            }
            Stmt::Region { args, body, .. } => {
                c.calls += 1;
                args.iter().for_each(|a| arg(a, k, c));
                stmts(body, k, c);
            }
            Stmt::Drop(_) => c.drops += 1,
            Stmt::Event(ev) => ev.vals.iter().for_each(|e| expr(e, k, c)),
            Stmt::Break | Stmt::Continue | Stmt::LendOut(_) => {}
        }
    }
}

// Match the C++ emitter's borrowed bindings. A shallow read merely
// copies the storage header. Calls still run and charge their operands.
fn borrowed(e: &Expr<CTy>, k: &Count, c: &mut Census) {
    if matches!(e.kind, EK::Copy(_)) {
        return;
    }
    if let EK::MakeStruct(fields) = &e.kind {
        if !fields.iter().any(|x| matches!(x.ty, CTy::Lent(_))) {
            fields.iter().for_each(|x| borrowed(x, k, c));
            return;
        }
    }
    expr(e, k, c);
}

fn arg(a: &Arg<CTy>, k: &Count, c: &mut Census) {
    match a {
        Arg::Value(e) => expr(e, k, c),
        Arg::View(_) | Arg::Lend(_) => {}
    }
}

fn expr(e: &Expr<CTy>, k: &Count, c: &mut Census) {
    match &e.kind {
        EK::Copy(_) => c.copies += u32::from(k.p.stores(&e.ty)),
        EK::Move(_) => c.moves += 1,
        EK::MakeStruct(es) | EK::MakeClosure(es) => es.iter().for_each(|e| expr(e, k, c)),
        EK::WalkBuild { gen, .. } => match *gen {},
        EK::Inject(e) | EK::Widen(e) | EK::MakeUnion(_, e) => expr(e, k, c),
        EK::Intr(i, args, _) => {
            c.allocs += u32::from(matches!(i, Intr::RawNew | Intr::RawCap));
            c.bounds += u32::from(*i == Intr::CheckKey);
            c.checks += u32::from(matches!(
                i,
                Intr::CheckRange | Intr::CheckVariant | Intr::CheckToken | Intr::CheckInput
            ));
            args.iter().for_each(|a| arg(a, k, c));
        }
        EK::Call(t, args, _) => {
            c.calls += 1;
            let clone = matches!(t, Target::Inst(i) if k.clones.contains(i));
            let copies = u32::from(clone && k.p.stores(&e.ty));
            c.copies += copies;
            c.clones += copies;
            args.iter().for_each(|a| arg(a, k, c));
        }
        EK::CallValue(f, args, _) => {
            c.calls += 1;
            expr(f, k, c);
            args.iter().for_each(|a| arg(a, k, c));
        }
        EK::Int(_)
        | EK::TypeValue(_)
        | EK::F64(_)
        | EK::Bool(_)
        | EK::Kept(..)
        | EK::Unit
        | EK::Pass(..)
        | EK::AddrOf(_)
        | EK::Lent(_)
        | EK::Text(_)
        | EK::Tag(_)
        | EK::DomLen(_)
        | EK::DomLo(_)
        | EK::DomHeld(_)
        | EK::DomCounted(_)
        | EK::HasBound(..) => {}
    }
}
