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

/// One body's type or set variables. They are numbered from `base` on, after those of the
/// body around it, so a number this body did not make is told apart: one below `base`, or
/// one of a body checked to its end inside it (`closed`), is another body's.
#[derive(Debug, Clone)]
pub(super) struct Vars<T> {
    pub(super) base: usize,
    pub(super) vars: Vec<T>,
    pub(super) closed: Vec<std::ops::Range<usize>>,
}

impl<T> Default for Vars<T> {
    fn default() -> Self {
        Vars {
            base: 0,
            vars: Vec::new(),
            closed: Vec::new(),
        }
    }
}

impl<T> Vars<T> {
    pub(super) fn end(&self) -> usize {
        self.base + self.vars.len()
    }
    pub(super) fn push(&mut self, v: T) -> usize {
        self.vars.push(v);
        self.end() - 1
    }
    /// The store of a body opened inside this one.
    pub(super) fn after(&self) -> Vars<T> {
        Vars {
            base: self.end(),
            ..Vars::default()
        }
    }
    /// Whether `x` is another body's variable.
    pub(super) fn foreign(&self, x: usize) -> bool {
        x < self.base || x >= self.end() || unify::in_closed(&self.closed, x)
    }
    /// Takes back the numbers of `inner`, a body opened inside this one and now checked to its end.
    pub(super) fn close(&mut self, inner: Vars<T>) {
        debug_assert_eq!(inner.base, self.end());
        let end = inner.end();
        self.vars.extend(inner.vars);
        unify::close(&mut self.closed, inner.base..end);
    }
}

impl<T> std::ops::Index<usize> for Vars<T> {
    type Output = T;
    fn index(&self, x: usize) -> &T {
        &self.vars[x - self.base]
    }
}

impl<T> std::ops::IndexMut<usize> for Vars<T> {
    fn index_mut(&mut self, x: usize) -> &mut T {
        &mut self.vars[x - self.base]
    }
}

/// What a body keeps of its own while another body is checked inside it: each body's
/// variables start at its `base`, and what it left to decide at its close stays its own.
pub(super) struct Outer {
    tys: Vars<TyVar>,
    sets: Vars<SetVar>,
    foreign: u32,
    foreign_reads: u32,
    adds: Adds,
    records: (Vec<LambdaId>, Vec<AddedId>),
    rejects: Vec<(cpl_base::ids::SourceId, formal::Rejected)>,
    unmet_said: std::collections::HashMap<(cpl_base::ids::SourceId, Ty, TraitId), Cause>,
    left_parts: HashSet<cpl_base::ids::SourceId>,
    defaulted: Vec<(StructId, Vec<Ty>)>,
    default_int: Vec<Ty>,
    obligations: Vec<(Ty, decls::TraitRef, cpl_base::ids::SourceId, Origin)>,
    list_doms: Vec<(Ty, usize, Span)>,
}

impl Body {
    /// Opens a body inside this one, its variables numbered after this one's.
    pub(super) fn open(&mut self) -> Outer {
        let (tys, sets) = (self.solver.tys.after(), self.solver.sets.after());
        Outer {
            tys: std::mem::replace(&mut self.solver.tys, tys),
            sets: std::mem::replace(&mut self.solver.sets, sets),
            foreign: std::mem::take(&mut self.foreign),
            foreign_reads: self.foreign_reads.replace(0),
            adds: std::mem::take(&mut self.adds),
            records: std::mem::take(&mut self.records),
            rejects: std::mem::take(&mut self.rejects),
            unmet_said: std::mem::take(&mut self.unmet_said),
            left_parts: std::mem::take(&mut self.left_parts),
            defaulted: std::mem::take(&mut self.defaulted),
            default_int: std::mem::take(&mut self.default_int),
            obligations: std::mem::take(&mut self.obligations),
            list_doms: std::mem::take(&mut self.list_doms),
        }
    }
    /// Gives the body around the closed one back what `open` kept.
    pub(super) fn reopen(&mut self, o: Outer) {
        let tys = std::mem::replace(&mut self.solver.tys, o.tys);
        let sets = std::mem::replace(&mut self.solver.sets, o.sets);
        self.solver.tys.close(tys);
        self.solver.sets.close(sets);
        self.foreign = o.foreign;
        self.foreign_reads.set(o.foreign_reads);
        (self.adds, self.records) = (o.adds, o.records);
        (self.rejects, self.defaulted) = (o.rejects, o.defaulted);
        self.unmet_said = o.unmet_said;
        self.left_parts = o.left_parts;
        (self.default_int, self.obligations, self.list_doms) =
            (o.default_int, o.obligations, o.list_doms);
    }
}
