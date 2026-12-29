//! The solver's state (check.md 5.2, 5.4): a body's type and set variables, and the undo log a
//! trial's writes go to so `discard` can put them back. K5 moves `unify`, `occurs` and the
//! variables' reads here; it never reports.

use super::nest::{TyVar, Vars};
use super::SetVar;
use super::*;

#[derive(Default)]
pub(super) struct Solver {
    /// This body's type and set variables.
    pub(super) tys: Vars<TyVar>,
    pub(super) sets: Vars<SetVar>,
    /// What the open trials' writes overwrote, newest last, for `discard` to put back.
    pub(super) undo: Vec<Undo>,
    /// How many trials are open: a write is logged only inside one.
    pub(super) trials: usize,
    /// How many set parameters the body's fn takes, its result slots last: `SetTy::Param(i)`.
    pub(super) params: usize,
}

/// A write a trial made, as what it overwrote: `discard` puts it back.
pub(super) enum Undo {
    /// Type variable `x`'s solution and remembered failure before the write.
    Var(usize, Option<Ty>, Option<Cause>),
    /// Set variable `x` before the write.
    Set(usize, SetVar),
    /// What fn `k.0`'s set `k.1` held from this body before the write.
    ParamAdd((FnId, usize), usize),
    /// What global `k.0`'s set `k.1` held from this body before the write.
    GlobalAdd((usize, usize), usize),
    /// The use that decided variable `x`, first noted inside the trial.
    Decided(usize),
}
