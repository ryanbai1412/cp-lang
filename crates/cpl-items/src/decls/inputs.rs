//! What a program's declarations read of its own modules, as a value: an edit that leaves it
//! equal leaves `collect`'s answer equal, so the declarations need not be made again.
use super::collect::Prepared;
use super::read::ModuleRead;
use crate::modules::Module;
use crate::records::Written;
use cpl_base::ids::StableHasher;
use cpl_syntax::ast::{self, AstNode};
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// Everything `collect` reads of the modules after std's, with which modules a program loads
/// and its prelude: the forms, and the three facts it takes from bodies.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DeclInputs {
    mods: Vec<ModInput>,
    pub(super) reads: Vec<Arc<ModuleRead>>,
    /// Record shapes, rows and `without` forms, bodies included.
    pub(super) records: Vec<Arc<Written>>,
    pub(super) seen: Vec<bool>,
    pub(super) prelude: BTreeMap<String, String>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
struct ModInput {
    name: String,
    within: Option<String>,
    /// The items whose fns have type parameters, whole: `domain_params` reads their bodies.
    generic: u64,
}

/// What `collect(std, mods, seen, prelude)` reads of `mods` past std's.
pub fn decl_inputs<'a>(
    std: &Prepared,
    mods: &[Module],
    reads: Vec<Arc<ModuleRead>>,
    seen: &[bool],
    prelude: impl IntoIterator<Item = (&'a String, &'a String)>,
) -> DeclInputs {
    let from = std.d.module_names.len().min(mods.len());
    let variadics: Vec<(String, Vec<String>)> = (std.variadics.iter().cloned())
        .chain(crate::records::variadics(&mods[from..]))
        .collect();
    assert_eq!(reads.len(), mods.len() - from);
    let records = mods[from..]
        .iter()
        .map(|m| Arc::new(crate::records::written(std::slice::from_ref(m), &variadics)))
        .collect();
    let mods = mods[from..]
        .iter()
        .map(|m| ModInput {
            name: m.name.clone(),
            within: m.within.clone(),
            generic: generic(m),
        })
        .collect();
    DeclInputs {
        mods,
        reads,
        records,
        seen: seen.to_vec(),
        prelude: prelude
            .into_iter()
            .map(|(a, b)| (a.clone(), b.clone()))
            .collect(),
    }
}

fn generic(m: &Module) -> u64 {
    let mut h = StableHasher::new(0);
    for it in m.items.iter() {
        let syntax = it.item.syntax();
        if syntax
            .descendants()
            .any(|n| ast::GenericParams::cast(n).is_some())
        {
            it.id.hash(&mut h);
            syntax.each_token(|start, text| (start, text).hash(&mut h));
        }
    }
    h.finish()
}

impl cpl_base::show::Show for DeclInputs {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("modules", self.mods.len());
    }
}
