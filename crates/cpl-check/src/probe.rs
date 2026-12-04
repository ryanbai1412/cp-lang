//! Speculative checks: a probe checks a form, reads what it needs and leaves no trace in the
//! checker's output (editor/resolution.md §3).

use super::*;

/// How far the checker's output reached at one point.
#[derive(Clone, Copy)]
pub(super) struct Mark {
    pub(super) errors: usize,
    pub(super) obligations: usize,
    refused: usize,
    resolved: usize,
    default_int: usize,
    scoped: usize,
    assigning: Option<Span>,
}

impl Infer<'_> {
    pub(super) fn mark(&self) -> Mark {
        Mark {
            errors: self.errors.len(),
            obligations: self.b.obligations.len(),
            refused: self.b.refused_names.len(),
            resolved: self.b.recorded.resolved.len(),
            default_int: self.b.default_int.len(),
            scoped: self.b.recorded.scopes.len(),
            assigning: self.b.assigning,
        }
    }
    /// Drops everything the checker output since `mark`.
    pub(super) fn rewind(&mut self, mark: Mark) {
        self.errors.truncate(mark.errors);
        self.b.obligations.truncate(mark.obligations);
        self.b.refused_names.truncate(mark.refused);
        self.b.recorded.resolved.truncate(mark.resolved);
        self.b.default_int.truncate(mark.default_int);
        self.b.recorded.scopes.truncate(mark.scoped);
        self.b.assigning = mark.assigning;
    }
    /// Drops what the checker said since `mark` and keeps what it resolved: for the parts of a
    /// form it refuses, whose errors come from the types the form would have given them.
    pub(super) fn unsay(&mut self, mark: Mark) {
        self.errors.truncate(mark.errors);
        self.b.obligations.truncate(mark.obligations);
        self.b.refused_names.truncate(mark.refused);
    }
    /// Says nothing more about the unknown name `n` in this body.
    pub(super) fn refuse_name(&mut self, n: &str) {
        if !self.b.refused_names.iter().any(|r| r == n) {
            self.b.refused_names.push(n.to_string());
        }
    }
    pub(super) fn erred_since(&self, mark: Mark) -> bool {
        self.errors.len() > mark.errors
    }
    /// `f`'s answer, with nothing it output kept.
    pub(super) fn probe<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let mark = self.mark();
        let answer = f(self);
        self.rewind(mark);
        answer
    }
}
