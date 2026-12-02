//! What a linked fn's code does that costs at run time (signals.md 7a, "Generated code"):
//! heap copies, moves, drops, bounds and other checks, allocations, and calls left uninlined.
//! Counted on any linked IR; `cpl-next code` counts optimized IR, what the backends run.
use crate::ir::{Arg, CheckKind, Expr, Func, Intr, Stmt, EK};
use crate::prog::{CTy, Program};

/// One fn's counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Census {
    /// Reads of a value that holds storage, copied: a deep copy each time it runs.
    pub copies: u32,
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

/// `f`'s counts, `p` saying which types hold storage.
pub fn of(f: &Func<CTy>, p: &Program) -> Census {
    let mut c = Census::default();
    stmts(&f.body, p, &mut c);
    c
}

fn stmts(b: &[Stmt<CTy>], p: &Program, c: &mut Census) {
    for s in b {
        match s {
            Stmt::Let(_, e)
            | Stmt::Assign(_, e)
            | Stmt::Expr(e)
            | Stmt::Yield(e)
            | Stmt::Fact(e) => expr(e, p, c),
            Stmt::If(e, t, f) => {
                expr(e, p, c);
                stmts(t, p, c);
                stmts(f, p, c);
            }
            Stmt::Loop(body, step, _) => {
                stmts(body, p, c);
                stmts(step, p, c);
            }
            Stmt::Switch(e, arms) => {
                expr(e, p, c);
                arms.iter().for_each(|a| stmts(a, p, c));
            }
            Stmt::Return(e) => e.iter().for_each(|e| expr(e, p, c)),
            Stmt::Check { kind, cond, .. } => {
                match kind {
                    CheckKind::Domain | CheckKind::Key => c.bounds += 1,
                    CheckKind::Assert
                    | CheckKind::RangeStore
                    | CheckKind::ReadRange
                    | CheckKind::Unwrap
                    | CheckKind::Todo
                    | CheckKind::Untyped => c.checks += 1,
                }
                expr(cond, p, c);
            }
            Stmt::Region { args, body, .. } => {
                c.calls += 1;
                args.iter().for_each(|a| arg(a, p, c));
                stmts(body, p, c);
            }
            Stmt::Drop(_) => c.drops += 1,
            Stmt::Event(ev) => ev.vals.iter().for_each(|e| expr(e, p, c)),
            Stmt::Break | Stmt::Continue | Stmt::LendOut(_) => {}
        }
    }
}

fn arg(a: &Arg<CTy>, p: &Program, c: &mut Census) {
    match a {
        Arg::Value(e) => expr(e, p, c),
        Arg::View(_) | Arg::Lend(_) => {}
    }
}

fn expr(e: &Expr<CTy>, p: &Program, c: &mut Census) {
    match &e.kind {
        EK::Copy(_) => c.copies += u32::from(p.stores(&e.ty)),
        EK::Move(_) => c.moves += 1,
        EK::MakeStruct(es) | EK::MakeClosure(es) => es.iter().for_each(|e| expr(e, p, c)),
        EK::Inject(e) | EK::Widen(e) | EK::MakeUnion(_, e) => expr(e, p, c),
        EK::Intr(i, args, _) => {
            c.allocs += u32::from(matches!(i, Intr::RawNew | Intr::RawCap));
            c.bounds += u32::from(*i == Intr::CheckKey);
            c.checks += u32::from(matches!(
                i,
                Intr::CheckRange | Intr::CheckVariant | Intr::CheckToken | Intr::CheckInput
            ));
            args.iter().for_each(|a| arg(a, p, c));
        }
        EK::Call(_, args, _) => {
            c.calls += 1;
            args.iter().for_each(|a| arg(a, p, c));
        }
        EK::CallValue(f, args, _) => {
            c.calls += 1;
            expr(f, p, c);
            args.iter().for_each(|a| arg(a, p, c));
        }
        EK::Int(_)
        | EK::TypeValue(_)
        | EK::F64(_)
        | EK::Bool(_)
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
