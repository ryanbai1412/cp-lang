//! The local a region binds.
use super::Lw;
use cpl_next_check::VarRef;
use cpl_next_decls::diag::Msg;
use cpl_next_ty::ty::Ty;

impl Lw<'_> {
    /// The local a region's bound variable is: for a lend it stands for the callee's place.
    pub(super) fn region_local(&mut self, var: &VarRef) -> usize {
        // The bound variable is always a local of this fn: for a lend it stands for the callee's place.
        // Inside a lambda it is already one of the lambda's own locals, numbered there.
        let remapped = self.remap.get(var).copied();
        let ty = match (var, remapped) {
            (_, Some(r)) => self.locals[r].clone(),
            (VarRef::Local(l), None) if !self.in_main => self.locals[*l].clone(),
            (VarRef::Local(l), None) => self.locals.get(*l).cloned().unwrap_or(Ty::Error),
            (VarRef::Global(g), None) => self.globals[*g].clone(),
            (VarRef::Named(_), None) => {
                self.errors
                    .push(Msg::internal("a const bound in a body".to_string()));
                Ty::Error
            }
        };
        match (var, remapped) {
            (_, Some(r)) => r,
            (VarRef::Local(l), None) if !self.in_main => *l,
            (VarRef::Local(_) | VarRef::Global(_) | VarRef::Named(_), None) => {
                let l = self.temp(ty.clone());
                self.remap.insert(*var, l);
                l
            }
        }
    }
}
