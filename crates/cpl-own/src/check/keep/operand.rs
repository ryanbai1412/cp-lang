//! Visit each operand once, carrying a read loan through wrappers into their fields.
use super::{caps, Keep};
use cpl_ir::ir::{Arg, Expr, Passed, Target, EK};
use cpl_ty::ty::Ty;

impl Keep<'_> {
    pub(super) fn expr(&mut self, e: &Expr<Ty>) {
        self.operand(e, false);
    }

    /// A wrapper passed for reading lends its contents too (R05.7.2).
    fn component(&mut self, x: &Expr<Ty>, lent: bool) {
        self.operand(x, lent);
        if !lent {
            self.field_transfer(x);
        }
    }

    pub(super) fn operand(&mut self, e: &Expr<Ty>, lent: bool) {
        if e.site != 0 {
            self.near = e.site;
        }
        match &e.kind {
            EK::WalkBuild { each, .. } => self.component(each, false),
            EK::MakeStruct(xs) => xs.iter().for_each(|x| self.component(x, lent)),
            EK::MakeClosure(xs) => {
                for x in xs {
                    self.expr(x);
                    if matches!(x.kind, EK::Move(_)) {
                        self.field_transfer(x);
                    }
                }
            }
            EK::Inject(x) | EK::Widen(x) => {
                self.component(x, lent);
                self.owned_slot(x, &e.ty, e.site);
            }
            EK::MakeUnion(_, x) => self.component(x, lent),
            EK::Call(t, args, site) => {
                // A closure given to a plain-typed result is still held by it (R06.2).
                let made = (args.iter())
                    .any(|a| matches!(a, Arg::Value(Passed(_, x)) if caps::makes_closure(x)));
                self.args(e, args, made || !self.b.plain(&e.ty));
                let callee = self.conflicts.effects().callee_touch(Some(t), None);
                self.call_effects(Some(t), &callee, e.site);
                self.conflicts.invocation(*site, Some(t), callee, args);
                if let Target::Fn(f) = t {
                    let params = self.b.d.param_tys(f.decl);
                    self.cell_writes(f, args, &params, e.site);
                    self.owned_args(args, &params);
                }
            }
            EK::Intr(_, args, site) => {
                self.args(e, args, false);
                self.conflicts
                    .invocation(*site, None, Default::default(), args);
            }
            EK::CallValue(g, args, site) => {
                // A callable binding is used by the call as a whole.
                if let EK::Copy(p) | EK::Move(p) | EK::Pass(p, ..) = &g.kind {
                    self.available(p, e.site);
                } else {
                    self.expr(g);
                }
                self.args(e, args, false);
                let callee = self.conflicts.effects().callee_touch(None, Some(g));
                self.call_effects(None, &callee, e.site);
                self.conflicts.invocation(*site, None, callee, args);
            }
            EK::Int(_)
            | EK::TypeValue(_)
            | EK::F64(_)
            | EK::Bool(_)
            | EK::Kept(..)
            | EK::Unit
            | EK::Text(_)
            | EK::DomLen(_)
            | EK::DomLo(_)
            | EK::DomHeld(_)
            | EK::DomCounted(_)
            | EK::HasBound(..) => {}
            EK::Tag(p)
            | EK::Copy(p)
            | EK::Move(p)
            | EK::Pass(p, ..)
            | EK::AddrOf(p)
            | EK::Lent(p) => self.available(p, e.site),
        }
    }
}
