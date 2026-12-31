//! A module's answer, the scope half (items.md 7a, A3 (b)): what each name means in it, what it
//! exports and the errors it says beside its items'.
use std::sync::Arc;

use super::{Decls, FnId, ModId, Named, View};
use crate::diag::Msg;
use crate::sym::{Sym, SymMap};
use cpl_base::ids::ItemId;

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
    /// Each fn of the module that stands for a name, with the overloads it stands for.
    pub overloads: Vec<(FnId, Vec<FnId>)>,
    /// Each fn of the module with the other form of its place pair (both ways).
    pub place_pairs: Vec<(FnId, FnId)>,
    /// Whether it is the program's module, the one whose top-level statements run.
    pub program: bool,
    /// Its top-level statements, in order: none but the program's has any.
    pub statements: Vec<ItemId>,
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
            overloads: (d.fns.ids())
                .filter(|f| d.fns[*f].module == m)
                .filter_map(|f| d.overloads.get(&f).map(|o| (f, o.clone())))
                .collect(),
            place_pairs: (d.place_pairs.iter())
                .filter(|(f, _)| d.fns[**f].module == m)
                .map(|(f, g)| (*f, *g))
                .collect(),
            program: d.program == m,
            statements: match d.program == m {
                true => d.statements.clone(),
                false => Vec::new(),
            },
        }
    }
}

impl cpl_base::show::Show for ModuleAnswer {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.field("name", cpl_base::log::Val::Text(self.name.clone()));
        out.count("exports", self.exports.len());
        out.count("errors", self.errors.len());
    }
}
