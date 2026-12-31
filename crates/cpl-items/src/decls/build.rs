//! How an item's signature is built over the other items' answers, read by key, without
//! writing the scope's tables (items.md 7(n)).
use super::bounds::RestTrait;
use super::forms::FnForm;
use super::hidden::Hidden;
use super::{Decls, Named, TraitId, View};
use crate::sym::Sym;
use crate::sym::{Added, SymLookup};
use crate::views::{Items, RoleRows, TypeTables};

/// What a builder reads of the scope: the other items' rows, aliases and roles by key and the
/// names interned so far. Collect gives its tables; the driver, each read a query.
#[derive(Clone, Copy)]
pub(super) struct SigCx<'a> {
    pub items: &'a dyn Items,
    pub syms: &'a dyn SymLookup,
    pub tables: &'a dyn TypeTables,
    pub roles: &'a dyn RoleRows,
}

impl Decls {
    pub(super) fn cx(&self) -> SigCx<'_> {
        SigCx {
            items: self,
            syms: &self.syms,
            tables: self,
            roles: self,
        }
    }
    /// Runs builder step `f` over these tables read-only, joining the names it interns into
    /// them after (items.md 7(n)).
    pub(super) fn with_added<R>(&mut self, f: impl FnOnce(SigCx, &mut Added) -> R) -> R {
        let mut added = Added::over(&self.syms);
        let r = f(self.cx(), &mut added);
        let new = added.into_added();
        self.syms.join(&new);
        r
    }
}

/// A fn's bound heads with the traits its `..rest` parameters' records take (R06.1.5), its
/// read-only `[K]T` templates (R07.5.11) and the hidden parameters (R08.4.1) they add.
pub(super) struct FnHeads {
    pub rest_traits: Vec<RestTrait>,
    pub tpls: Vec<(usize, usize, Sym)>,
    pub hidden: Hidden,
}

/// Fn form `f`'s [`FnHeads`], each parameter they add pushed to `generics`; `named` is what a
/// name means in its module `names`.
pub(super) fn fn_heads(
    cx: SigCx,
    syms: &mut Added,
    (names, named): (&View, &dyn Fn(Sym) -> Option<Named>),
    f: &FnForm,
    from_sig: bool,
    generics: &mut Vec<Sym>,
) -> FnHeads {
    // The bounds' traits, each the `j`th of its parameter's, then each `without` a row-bound
    // parameter's record takes, whose trait's associated type is a parameter too (R08.4.1).
    let mut heads: Vec<(Sym, usize, TraitId, usize)> = Vec::new();
    for b in &f.bounds {
        if let Some((n, k)) = super::bound_trait(cx.syms, &b.tr) {
            if let Some(Named::Trait(tr)) = named(n) {
                super::bounds::push_heads(cx, &mut heads, b.param, tr, k);
            }
        }
    }
    let mut rest_traits = Vec::new();
    for (r, form) in super::rests::rest_forms(cx, names, f) {
        let tr = (cx.syms.get(&crate::records::without_name(&form))).and_then(named);
        if let Some(Named::Trait(tr)) = tr {
            let j = heads.iter().filter(|h| h.0 == r).count();
            heads.push((r, j, tr, form.0.len()));
            rest_traits.push(((r, form), (tr, j)));
        }
    }
    let tpls = super::indexed::params(cx, syms, f, from_sig, generics, &mut heads);
    let hidden = super::hidden::hidden_params(cx, syms, &heads, generics);
    FnHeads {
        rest_traits,
        tpls,
        hidden,
    }
}
