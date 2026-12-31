//! A module's answer, the scope half (items.md 7a, A3 (b)): what each name means in it, what it
//! exports and the errors it says beside its items'.
use std::sync::Arc;

use super::{Decls, ModId, Named, View};
use crate::diag::Msg;
use crate::sym::{Sym, SymMap};

#[derive(Clone, PartialEq, Default)]
pub struct ModuleAnswer {
    pub name: String,
    /// The module an inline `mod` of it sits in.
    pub within: Option<ModId>,
    pub view: Arc<View>,
    /// The names two of its `use` lines import as different items, by number.
    pub ambiguous: Vec<Sym>,
    pub exports: Arc<SymMap<(Named, bool)>>,
    pub errors: Vec<Msg>,
}

impl ModuleAnswer {
    pub fn of(d: &Decls, m: ModId) -> ModuleAnswer {
        let mut ambiguous: Vec<Sym> = d.ambiguous[m.0].iter().copied().collect();
        ambiguous.sort_by_key(|s| s.0);
        ModuleAnswer {
            name: d.module_names[m.0].clone(),
            within: d.within[m.0],
            view: d.views[m.0].clone(),
            ambiguous,
            exports: d.exports[m.0].clone(),
            errors: d.module_errors[m.0].clone(),
        }
    }
}
