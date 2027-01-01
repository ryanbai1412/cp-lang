//! What of the table the top level's check seeds, apart from the rest of it, so an edit that
//! keeps it reruns no top-level check by it (items.md I6).
use crate::decls::{ConstInts, Decls};
use cpl_base::ids::{ItemId, SourceId};
use cpl_base::show::{Names, Show, Shown};
use cpl_ty::ty::{FnId, StructId};

/// The top level's seeds: misdeclarations, impls clashing once constants are read, test and
/// interactor fns, the statements in order, and each struct with whether its module is loaded.
#[derive(Clone, Default, PartialEq)]
pub struct Seed {
    pub misdeclared: Vec<(SourceId, cpl_diag::Code, String)>,
    pub clashes: Vec<(SourceId, String)>,
    pub test_fns: Vec<(FnId, SourceId)>,
    pub interactor_fns: Vec<(FnId, SourceId)>,
    pub checker_fns: Vec<(FnId, SourceId)>,
    pub statements: Vec<ItemId>,
    pub structs: Vec<(StructId, bool)>,
}

impl Decls {
    /// The top level's seeds, with constants read by `consts`.
    pub fn seed(&self, consts: &dyn ConstInts) -> Seed {
        Seed {
            misdeclared: self.misdeclared.clone(),
            clashes: self.const_clashes(consts),
            test_fns: self.test_fns.clone(),
            interactor_fns: self.interactor_fns.clone(),
            checker_fns: self.checker_fns.clone(),
            statements: self.statements.clone(),
            structs: (self.structs.ids())
                .map(|s| (s, self.seen(self.structs[s].module)))
                .collect(),
        }
    }
}

impl Show for Seed {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.count("statements", self.statements.len());
        out.count("structs", self.structs.len());
    }
}
