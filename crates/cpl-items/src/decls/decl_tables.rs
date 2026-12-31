//! The scope-wide tables a check reads by name: each name's text, the top-level domains and
//! types, the domains' shown names and the modules the program sees.

use super::{Decls, ModId};
use crate::sym::{Sym, SymMap, Syms};
use cpl_base::ids::ItemId;
use cpl_ty::ty::{DomId, Ty};
use std::collections::BTreeMap;

/// The tables a scope's checks read by name, copied from its declarations.
#[derive(Default, Clone, PartialEq, Debug)]
pub struct DeclTables {
    pub syms: Syms,
    /// Each top-level type, in row order.
    pub top_types: Vec<(Sym, ItemId, Ty)>,
    pub top_doms: SymMap<Ty>,
    /// The name a domain is declared under.
    pub top_dom_names: BTreeMap<DomId, Sym>,
    /// Each fresh domain's shown name, in the order made.
    pub fresh_doms: Vec<(DomId, String)>,
    /// Whether each module is loaded, by module number.
    pub seen: Vec<bool>,
}

impl DeclTables {
    pub fn of(d: &Decls) -> DeclTables {
        DeclTables {
            syms: d.syms.clone(),
            top_types: d.top_types.clone(),
            top_doms: (d.top_doms.iter()).map(|(s, t)| (*s, t.clone())).collect(),
            top_dom_names: (d.top_dom_names.iter())
                .map(|(c, s)| (c.clone(), *s))
                .collect(),
            fresh_doms: d.fresh_doms.clone(),
            seen: d.seen.clone(),
        }
    }
    pub fn top_type(&self, name: Sym) -> Option<(ItemId, Ty)> {
        let (i, t) = super::top_type(&self.top_types, name)?;
        Some((i.clone(), t.clone()))
    }
    pub fn fresh_name(&self, c: &DomId) -> Option<String> {
        (self.fresh_doms.iter())
            .find(|f| f.0 == *c)
            .map(|f| f.1.clone())
    }
    pub fn seen(&self, m: ModId) -> bool {
        self.seen.get(m.0).copied().unwrap_or(true)
    }
}

cpl_persist::persist!(DeclTables {
    syms,
    top_types,
    top_doms,
    top_dom_names,
    fresh_doms,
    seen,
});

impl cpl_base::show::Show for DeclTables {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("syms", self.syms.len());
        out.count("top_types", self.top_types.len());
        out.count("top_doms", self.top_doms.len());
        out.count("fresh_doms", self.fresh_doms.len());
    }
}
