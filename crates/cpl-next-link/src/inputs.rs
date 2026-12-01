//! What link reads beyond the bodies, each answer by key.
use cpl_next_ir::ir::{Func, FuncKey};
use cpl_next_ir::whole::GlobalId;
use cpl_next_ty::ty::{AddedId, FnId, FnRef, SetAdds, SetTy, Ty};

/// `generic(ItemId)`: one fn's generic IR.
pub trait Generics {
    fn generic(&self, key: &FuncKey) -> Option<&Func<Ty>>;
}

/// What the checker's set adds say: what a fn's body adds to its `slot`-th set parameter, what
/// the top level puts in a global's sets, and the call a `SetTy::AddedAt` names.
pub trait Summaries {
    fn adds(&self, f: FnId, slot: usize) -> Option<SetTy>;
    fn global_set(&self, g: GlobalId, k: usize) -> Option<SetTy>;
    fn added_at(&self, c: AddedId) -> Option<(FnRef, usize)>;
}

impl Summaries for SetAdds {
    fn adds(&self, f: FnId, slot: usize) -> Option<SetTy> {
        self.params.get(&(f, slot)).cloned()
    }
    fn global_set(&self, g: GlobalId, k: usize) -> Option<SetTy> {
        self.globals.get(&(g.0, k)).cloned()
    }
    fn added_at(&self, c: AddedId) -> Option<(FnRef, usize)> {
        self.calls.get(&c).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoFns;
    impl Generics for NoFns {
        fn generic(&self, _: &FuncKey) -> Option<&Func<Ty>> {
            None
        }
    }

    #[test]
    fn a_generics_view_answers_by_key() {
        let g: &dyn Generics = &NoFns;
        assert!(g.generic(&FuncKey::Main).is_none());
    }
}
