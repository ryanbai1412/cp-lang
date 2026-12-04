//! The local a region binds.
use super::Lw;
use cpl_check::VarRef;
use cpl_items::diag::Msg;
use cpl_ty::ty::Ty;

impl Lw<'_> {
    /// The local a region's bound variable is: for a lend it stands for the callee's place.
    pub(super) fn region_local(&mut self, var: &VarRef) -> usize {
        // The bound variable is always a local of this fn: for a lend it stands for the callee's place.
        // Inside a lambda it is already one of the lambda's own locals, numbered there.
        let remapped = self.f.remapped(var);
        let ty = match (var, remapped) {
            (_, Some(r)) => self.f.ty(r).clone(),
            (VarRef::Local(l), None) if !self.body.in_main => self.f.ty(*l).clone(),
            (VarRef::Local(l), None) => self.f.get(*l).cloned().unwrap_or(Ty::Error),
            (VarRef::Global(g), None) => self.globals[*g].clone(),
            (VarRef::Named(_), None) => {
                self.out
                    .errors
                    .push(Msg::internal("a const bound in a body".to_string()));
                Ty::Error
            }
        };
        match (var, remapped) {
            (_, Some(r)) => r,
            (VarRef::Local(l), None) if !self.body.in_main => *l,
            (VarRef::Local(_) | VarRef::Global(_) | VarRef::Named(_), None) => {
                let l = self.temp(ty.clone());
                self.f.map(*var, l);
                l
            }
        }
    }
}
