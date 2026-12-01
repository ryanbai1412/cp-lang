//! The driver's answers to the layers' input traits, read from the declarations.
use cpl_next_base::sym::Sym;
use cpl_next_decls::decls::{Owner, SelfMode};
use cpl_next_decls::views::Signatures;
use cpl_next_ir::ir::{Func, FuncKey};
use cpl_next_ty::roles::Role;
use cpl_next_ty::ty::{FnId, StructId, TraitId, Ty};
use std::collections::{BTreeSet, HashMap};

/// Ownership's view of the declarations.
pub(crate) struct OwnView<'a>(pub &'a dyn Signatures);

impl cpl_next_ir::order::Keys for OwnView<'_> {
    fn fn_place(&self, f: FnId) -> usize {
        self.0.fn_place(f)
    }
    fn struct_place(&self, s: StructId) -> usize {
        self.0.struct_place(s)
    }
    fn trait_place(&self, t: TraitId) -> usize {
        self.0.trait_place(t)
    }
}

impl cpl_next_own::OwnInputs for OwnView<'_> {
    fn lends(&self, f: FnId) -> BTreeSet<usize> {
        cpl_next_decls::views::lends(self.0, f)
    }
    fn declares_lends(&self, f: FnId) -> bool {
        self.0.f(f).lends.is_some()
    }
    fn has_receiver(&self, f: FnId) -> bool {
        self.0.f(f).self_mode != SelfMode::None
    }
    fn method_of(&self, f: FnId) -> Option<StructId> {
        match self.0.f(f).owner {
            Some(Owner::Struct(s)) => Some(s),
            _ => None,
        }
    }
    fn variadic(&self, f: FnId) -> Option<usize> {
        let fd = self.0.f(f);
        let recv = (fd.self_mode != SelfMode::None) as usize;
        fd.params.iter().position(|p| p.variadic).map(|i| i + recv)
    }
    fn bodiless(&self, f: FnId) -> bool {
        self.0.f(f).bodiless()
    }
    fn generator(&self, f: FnId) -> bool {
        matches!(self.0.f(f).region, Some((false, _)))
    }
    fn literal_maker(&self, f: FnId) -> bool {
        let d = self.0;
        let list = d.sym("[]").and_then(|op| d.literal_trait(op));
        d.role_fn(Role::StrLiteral) == Some(f)
            || matches!(d.f(f).owner, Some(Owner::Impl(k)) if Some(d.imp(k).trait_.tr) == list)
    }
    fn fields(&self, s: StructId) -> &[(Sym, Ty)] {
        &self.0.s(s).fields
    }
    fn cached(&self, s: StructId) -> &[bool] {
        &self.0.s(s).cached
    }
    fn text(&self, s: Sym) -> &str {
        self.0.text(s)
    }
    fn role_struct(&self, r: Role) -> Option<StructId> {
        self.0.role_struct(r)
    }
}

/// The program's lowered fns, which link reads by key.
pub(crate) struct Given(pub HashMap<FuncKey, Func<Ty>>);

impl Given {
    pub(crate) fn of(fs: &[Func<Ty>]) -> Self {
        Given(fs.iter().map(|f| (f.key.clone(), f.clone())).collect())
    }
}

impl cpl_next_link::Generics for Given {
    fn generic(&self, key: &FuncKey) -> Option<&Func<Ty>> {
        self.0.get(key)
    }
}
