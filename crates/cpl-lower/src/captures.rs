//! What a lifted lambda captures, and how each capture is passed.
use super::*;

impl Lw<'_> {
    /// How a closure holds each variable it reads from the fn around it: the place, its type,
    /// and whether it holds the value or its address.
    pub(super) fn captured<'v>(
        &self,
        vars: impl Iterator<Item = &'v VarRef>,
        moves: impl Fn(&VarRef) -> bool,
    ) -> Vec<(VarRef, Place<Ty>, Ty, Cap)> {
        // What the lambda reads from the fn around it: locals not bound inside it.
        // A binding inside a block is captured by value when the closure is made, at top level too:
        // a loop makes a new one each time round. Only the file's own top-level bindings are shared.
        // A `var` and a top-level binding are shared with the closure (spec R05.10.1): the capture
        // holds its address, and ownership decides whether that is a lend, a reference or a copy.
        let mut_locals = &self.body.mut_locals;
        let fields = cpl_items::fields::fields(self.items);
        let is_var = |v: &VarRef| match v {
            VarRef::Local(i) => mut_locals.get(*i).copied().unwrap_or(false),
            // A top-level block's binding is a global row, shared on the same terms as a local.
            VarRef::Global(g) => {
                (self.rows.get(*g)).is_none_or(|r| r.top || r.mutable || !r.ty.copied(&fields))
            }
            VarRef::Named(cpl_ir::whole::Named::Top(_)) => true,
            VarRef::Named(cpl_ir::whole::Named::Const(_)) => false,
        };
        let by_ref = |v: &VarRef, p: Place<Ty>, ty: Ty| -> (VarRef, Place<Ty>, Ty, Cap) {
            // A move closure takes every capture. A generator takes only
            // its evaluated arguments, whose slots can die before the walk.
            let cap = if moves(v) {
                Cap::Move
            } else if matches!(p, Place::Local(l) if self.f.holds_addr(l)) {
                Cap::Ptr
            } else if is_var(v) {
                // Ownership decides how it holds it: lent where nothing can reassign it, else
                // by reference (`cpl_own::lent`).
                Cap::Addr
            } else {
                Cap::Value
            };
            (*v, p, ty, cap)
        };
        vars.filter_map(|v| match (v, self.f.remapped(v)) {
            (_, Some(l)) => Some(by_ref(v, Place::Local(l), self.f.ty(l).clone())),
            (VarRef::Local(l), None) => Some(by_ref(v, Place::Local(*l), self.f.ty(*l).clone())),
            (VarRef::Global(g), None) if self.rows.get(*g).is_some_and(|r| moves(v) || !r.top) => {
                Some(by_ref(v, Place::Global(*g), self.rows[*g].ty.clone()))
            }
            (VarRef::Global(_) | VarRef::Named(_), None) => None,
        })
        .collect()
    }
    /// The values a closure is made from: each capture read, or its address taken; a `move`
    /// closure takes each heap capture over (R05.10.15).
    pub(super) fn capture_args(&self, caps: Vec<(VarRef, Place<Ty>, Ty, Cap)>) -> Vec<Expr<Ty>> {
        let fields = cpl_items::fields::fields(self.items);
        caps.into_iter()
            .map(|(_, p, ty, cap)| Expr {
                site: 0,
                kind: match cap {
                    Cap::Addr => EK::AddrOf(p),
                    Cap::Move if !ty.copied(&fields) => EK::Move(p),
                    Cap::Value | Cap::Move | Cap::Ptr => EK::Copy(p),
                },
                ty,
            })
            .collect()
    }
}
