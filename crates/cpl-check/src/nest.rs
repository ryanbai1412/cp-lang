//! A body's type and set variables, and opening a body inside another: each body numbers its
//! variables after the one around it and gets back what it kept when the inner one closes.

use super::*;

/// A type variable of a body: what it is solved to, where it was made, whether a type it was
/// compared with had failed, and whether the check that made it was dropped. A failure is
/// remembered, never bound: the variable stays open for what fixes it, and `close` reads the
/// failure if nothing does (check.md 4.2).
#[derive(Debug, Clone)]
pub(super) struct TyVar {
    pub(super) solved: Option<Ty>,
    pub(super) origin: VarOrigin,
    pub(super) failed: Option<Cause>,
    /// Made by a check whose output was dropped: its origin is in no tree the body keeps, so
    /// `close` settles it silently. Rollback takes its place in K5 (check.md 8).
    pub(super) dropped: bool,
}

/// Where a type variable was made, and as what: `close` reads it to settle a variable nothing
/// fixed, in origin order (check.md 4.2).
#[derive(Debug, Clone)]
pub(super) struct VarOrigin {
    /// The node it stands for. A span until diagnostics are keyed by node (check.md 8, K3b).
    pub(super) at: cpl_base::ids::SourceId,
    pub(super) kind: VarKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum VarKind {
    /// Type argument `k` of a use of a generic item: a call, a construction, a bound's trait or
    /// an impl met.
    TypeArg(Generic, usize),
    /// A parameter of an instance copy that its caller left open.
    Param,
    /// A lambda's unwritten result.
    Lambda,
    /// A written `_`.
    Hole,
    /// The items of a list, the value inside an optional.
    Element,
    /// The value of an expression that never ends, which its uses fix.
    Diverges,
}

/// The generic item a type argument belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Generic {
    Fn(FnId),
    Struct(StructId),
    Trait(TraitId),
    Impl(cpl_items::decls::ImplIdx),
    Alias(decls::AliasId),
}

/// One body's type or set variables; a number past them is another body's.
#[derive(Debug, Clone)]
pub(super) struct Vars<T> {
    pub(super) vars: Vec<T>,
}

impl<T> Default for Vars<T> {
    fn default() -> Self {
        Vars { vars: Vec::new() }
    }
}

impl<T> Vars<T> {
    pub(super) fn end(&self) -> usize {
        self.vars.len()
    }
    pub(super) fn push(&mut self, v: T) -> usize {
        self.vars.push(v);
        self.end() - 1
    }
    /// Whether `x` is another body's variable.
    pub(super) fn foreign(&self, x: usize) -> bool {
        x >= self.end()
    }
}

impl<T> std::ops::Index<usize> for Vars<T> {
    type Output = T;
    fn index(&self, x: usize) -> &T {
        &self.vars[x]
    }
}

impl<T> std::ops::IndexMut<usize> for Vars<T> {
    fn index_mut(&mut self, x: usize) -> &mut T {
        &mut self.vars[x]
    }
}
