//! A body's type and set variables, and opening a body inside another: each body numbers its
//! variables after the one around it and gets back what it kept when the inner one closes.

use super::*;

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
    tys: Vars<Option<Ty>>,
    sets: Vars<SetVar>,
    foreign: u32,
    foreign_reads: u32,
    adds: Adds,
    records: (Vec<LambdaId>, Vec<AddedId>),
    rejects: Vec<(cpl_base::ids::SourceId, formal::Rejected)>,
    unmet_said: std::collections::HashSet<(cpl_base::ids::SourceId, Ty, TraitId)>,
    left_parts: HashSet<cpl_base::ids::SourceId>,
    unsolved: Vec<(cpl_base::ids::SourceId, FnId, usize)>,
    defaulted: Vec<(StructId, Vec<Ty>)>,
    default_int: Vec<Ty>,
    obligations: Vec<(Ty, decls::TraitRef, cpl_base::ids::SourceId, Origin)>,
    list_doms: Vec<(Ty, usize, Span)>,
}

impl Body {
    /// Opens a body inside this one, its variables numbered after this one's.
    pub(super) fn open(&mut self) -> Outer {
        let (tys, sets) = (self.tys.after(), self.sets.after());
        Outer {
            tys: std::mem::replace(&mut self.tys, tys),
            sets: std::mem::replace(&mut self.sets, sets),
            foreign: std::mem::take(&mut self.foreign),
            foreign_reads: self.foreign_reads.replace(0),
            adds: std::mem::take(&mut self.adds),
            records: std::mem::take(&mut self.records),
            rejects: std::mem::take(&mut self.rejects),
            unmet_said: std::mem::take(&mut self.unmet_said),
            left_parts: std::mem::take(&mut self.left_parts),
            unsolved: std::mem::take(&mut self.unsolved),
            defaulted: std::mem::take(&mut self.defaulted),
            default_int: std::mem::take(&mut self.default_int),
            obligations: std::mem::take(&mut self.obligations),
            list_doms: std::mem::take(&mut self.list_doms),
        }
    }
    /// Gives the body around the closed one back what `open` kept.
    pub(super) fn reopen(&mut self, o: Outer) {
        let tys = std::mem::replace(&mut self.tys, o.tys);
        let sets = std::mem::replace(&mut self.sets, o.sets);
        self.tys.close(tys);
        self.sets.close(sets);
        self.foreign = o.foreign;
        self.foreign_reads.set(o.foreign_reads);
        (self.adds, self.records) = (o.adds, o.records);
        (self.rejects, self.unsolved, self.defaulted) = (o.rejects, o.unsolved, o.defaulted);
        self.unmet_said = o.unmet_said;
        self.left_parts = o.left_parts;
        (self.default_int, self.obligations, self.list_doms) =
            (o.default_int, o.obligations, o.list_doms);
    }
}
