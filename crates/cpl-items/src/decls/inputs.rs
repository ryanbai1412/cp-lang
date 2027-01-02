//! What a program's declarations read of its own modules, as a value: an edit that leaves it
//! equal leaves `collect`'s answer equal, so the declarations need not be made again.
use super::collect::Prepared;
use super::read::ModuleRead;
use crate::modules::Module;
use crate::records::Written;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Everything `collect` reads of the modules after std's, with which modules a program loads
/// and its prelude, including forms and record shapes found inside bodies.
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

impl cpl_base::show::Show for DeclInputs {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("modules", self.mods.len());
    }
}
