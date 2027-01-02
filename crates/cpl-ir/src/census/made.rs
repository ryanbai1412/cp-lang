//! The deep copies a fn makes that its source never wrote (decision 767: after ownership every
//! deep copy is a written `.clone()`), each with what uses the copy and what it copies, so a
//! count of them names its causes.
use super::Count;
use crate::ir::{Arg, Expr, Func, Mode, Place, Stmt, EK};
use crate::prog::{CTy, Program};

/// What takes the copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Use {
    /// A local is bound to or set to it.
    Bind,
    /// It is written into a field, a cell or a global.
    Store,
    /// It becomes a part of a struct, a union or a closure being built.
    Build,
    /// A call takes it by value.
    Arg,
    Return,
    Yield,
    /// A bare statement, a check or an event reads it.
    Read,
}

/// Where the copied value lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Root {
    /// A parameter the caller lends for reading.
    Lent,
    /// A parameter the fn owns or writes.
    Param,
    Local,
    Global,
}

/// One copy the compiler made: `whole` when it copies the root itself, not a part under it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Made {
    pub by: Use,
    pub root: Root,
    pub whole: bool,
    /// The role of the temporary the copy fills or reads (`$recv`, `$enum`), which names the
    /// compiler rule that asked for it; empty when only bindings the program names take part.
    pub temp: String,
}

/// Every copy `f` makes of a value holding storage where its source wrote no `.clone()`.
pub fn made(f: &Func<CTy>, p: &Program) -> Vec<Made> {
    let mut out = Vec::new();
    let clones = Default::default();
    stmts(
        &f.body,
        &Count {
            p,
            clones: &clones,
            f,
        },
        &mut out,
    );
    out
}

fn stmts(b: &[Stmt<CTy>], k: &Count, out: &mut Vec<Made>) {
    for s in b {
        match s {
            Stmt::Let(l, e) | Stmt::Assign(Place::Local(l), e) => {
                if !(k.f.is_lent(*l) && matches!(e.kind, EK::Copy(_))) {
                    let from = out.len();
                    expr(e, Use::Bind, k, out);
                    // The temporary a copy fills says more than the one it reads.
                    if let Some(role) = role(*l, k.f) {
                        (out[from..].iter_mut())
                            .filter(|m| m.by == Use::Bind)
                            .for_each(|m| m.temp.clone_from(&role));
                    }
                }
            }
            Stmt::Assign(_, e) => expr(e, Use::Store, k, out),
            Stmt::Expr(e) | Stmt::Fact(e) => expr(e, Use::Read, k, out),
            Stmt::Yield(e) => expr(e, Use::Yield, k, out),
            Stmt::If(e, t, f) => {
                expr(e, Use::Read, k, out);
                stmts(t, k, out);
                stmts(f, k, out);
            }
            Stmt::Loop(body, step, _) => {
                stmts(body, k, out);
                stmts(step, k, out);
            }
            Stmt::Switch(e, arms) => {
                expr(e, Use::Read, k, out);
                arms.iter().for_each(|a| stmts(a, k, out));
            }
            Stmt::Return(e) => e.iter().for_each(|e| expr(e, Use::Return, k, out)),
            Stmt::Walk { gen, .. } => match *gen {},
            Stmt::Check { cond, .. } => expr(cond, Use::Read, k, out),
            Stmt::Region { args, body, .. } => {
                args.iter().for_each(|a| arg(a, k, out));
                stmts(body, k, out);
            }
            Stmt::Event(ev) => ev.vals.iter().for_each(|e| expr(e, Use::Read, k, out)),
            Stmt::Drop(_) | Stmt::Break | Stmt::Continue | Stmt::LendOut(_) => {}
        }
    }
}

fn arg(a: &Arg<CTy>, k: &Count, out: &mut Vec<Made>) {
    if let Arg::Value(e) = a {
        expr(e, Use::Arg, k, out);
    }
}

fn expr(e: &Expr<CTy>, by: Use, k: &Count, out: &mut Vec<Made>) {
    match &e.kind {
        EK::Copy(q) if k.p.stores(&e.ty) => out.push(Made {
            by,
            root: root(q, k.f),
            whole: matches!(q, Place::Local(_) | Place::Global(_)),
            temp: (q.local().and_then(|l| role(l, k.f))).unwrap_or_default(),
        }),
        EK::MakeStruct(es) | EK::MakeClosure(es) => {
            es.iter().for_each(|e| expr(e, Use::Build, k, out));
        }
        EK::Inject(e) | EK::Widen(e) | EK::MakeUnion(_, e) => expr(e, Use::Build, k, out),
        EK::Intr(_, args, _) | EK::Call(_, args, _) => args.iter().for_each(|a| arg(a, k, out)),
        EK::CallValue(f, args, _) => {
            expr(f, Use::Read, k, out);
            args.iter().for_each(|a| arg(a, k, out));
        }
        EK::WalkBuild { gen, .. } => match *gen {},
        EK::Copy(_)
        | EK::Move(_)
        | EK::Int(_)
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

fn root(q: &Place, f: &Func<CTy>) -> Root {
    let Some(l) = q.local() else {
        return Root::Global;
    };
    match f.params.iter().find(|(p, _)| *p == l) {
        Some((_, Mode::Read)) => Root::Lent,
        Some(_) => Root::Param,
        None => Root::Local,
    }
}

/// The role of local `l` when it is a temporary the compiler made: its name without the
/// number that tells two of one role apart, so `$tuple214` and `$tuple90` are both `$tuple`.
fn role(l: usize, f: &Func<CTy>) -> Option<String> {
    let name = f.names.get(l)?;
    (f.temps.get(l) == Some(&true) && !name.is_empty()).then(|| {
        name.trim_end_matches(|c: char| c.is_ascii_digit())
            .to_owned()
    })
}
