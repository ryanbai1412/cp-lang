//! What a type written in a body is read in.

use super::*;

/// What a type written in a body is read against: its module's names, the body's type
/// parameters, and the domains it has in scope.
pub struct BodyScope<'a> {
    pub tables: &'a dyn TypeTables,
    pub names: &'a dyn Names,
    pub syms: &'a dyn crate::sym::SymLookup,
    pub m: ModId,
    pub generics: &'a [Sym],
    pub doms: Doms<'a>,
    pub scoped: &'a dyn Fn(&str) -> Option<Ty>,
    /// The item the body is in, where a constant type argument it writes is found.
    pub item: Option<ItemId>,
    /// Where a name a type writes names a struct, for the editor.
    pub seen: Option<&'a std::cell::RefCell<Vec<(cpl_diag::Span, StructId)>>>,
}

impl BodyScope<'_> {
    pub(super) fn run<R>(&self, f: impl FnOnce(&mut TyCx, &mut Vec<Msg>) -> R) -> (R, Vec<Msg>) {
        self.run_at(None, f)
    }
    pub(super) fn run_at<R>(
        &self,
        axes: Option<&Axes>,
        f: impl FnOnce(&mut TyCx, &mut Vec<Msg>) -> R,
    ) -> (R, Vec<Msg>) {
        let mut errors = Vec::new();
        let names = |n: Sym| self.names.named(self.m, n);
        let mut cx = TyCx {
            axes,
            names: &names,
            env: self.tables,
            syms: self.syms,
            item: self.item.clone(),
            generics: self.generics,
            outer: self.generics,
            args: None,
            expanding: Vec::new(),
            doms: self.doms,
            scoped: self.scoped,
            self_ty: None,
            self_name: None,
            rows: None,
            ret_slots: None,
            next_set: None,
            top_ranges: None,
            seen: self.seen,
        };
        let r = f(&mut cx, &mut errors);
        (r, errors)
    }
}
