//! `cpl build` leaves `debug(x)` out of the C++ it writes, so `x` must change nothing:
//! a change would happen in `cpl run` and not on the judge (Rtrace.4).
use super::{uses_args, uses_of, Conflicts, Use};
use cpl_diag::codes;
use cpl_ir::ir::{Arg, Expr, Place, Target, EK};
use cpl_ty::roles::Role;
use cpl_ty::ty::Ty;

impl Conflicts<'_> {
    /// Keeps a call or a made struct whose value lowering put in temp `l`, for a `debug` that
    /// reads it.
    pub(in crate::check) fn hoist(&mut self, l: usize, e: &Expr<Ty>) {
        let temp = self.f.temps.get(l).copied().unwrap_or(true);
        let from = copied(e)
            .and_then(|p| p.local())
            .and_then(|k| self.hoisted.get(&k));
        if let Some(e) = from.cloned().filter(|_| temp) {
            self.hoisted.insert(l, e);
        } else if temp && matches!(e.kind, EK::Call(..) | EK::CallValue(..) | EK::MakeStruct(_)) {
            self.hoisted.insert(l, e.clone());
        }
    }

    /// Reports a call of a `debug` role fn whose arguments write a variable, in place
    /// or through a call.
    pub(super) fn debug_changes(&mut self, site: u32, t: &Target<Ty>, args: &[Arg<Ty>]) {
        let debug = [Role::Debug, Role::DebugAll].map(|r| self.b.d.role_fn(r));
        if !matches!(t, Target::Fn(r) if debug.contains(&Some(r.decl))) {
            return;
        }
        let mut uses = Vec::new();
        uses_args(args, &mut uses);
        // Follow reads through temporary bindings, including calls inside a variadic pack.
        let mut seen = std::collections::BTreeSet::new();
        while let Some(u) = uses.pop() {
            if let Use::Read(Place::Local(l)) = u {
                if seen.insert(*l) {
                    if let Some(e) = self.hoisted.get(l) {
                        uses_of(e, &mut uses);
                    }
                }
            }
            if !self.writes(&u) {
                continue;
            }
            let m = "`debug(..)` is left out of the C++ that `cpl build` writes, and its argument \
                     changes a variable: the program would do it in `cpl run` and not on the judge";
            self.err_as(codes::DEBUG_CHANGES, site, m.into());
            return;
        }
    }

    fn writes(&self, u: &Use) -> bool {
        match u {
            Use::Write(_) => true,
            Use::Read(_) => false,
            Use::Call(t) => !self.effects().direct_touch(Some(t)).writes.is_empty(),
            Use::CallValue(g) => !self.effects().value(g).writes.is_empty(),
        }
    }
}

/// The place `x` copies or moves whole.
fn copied(x: &Expr<Ty>) -> Option<&Place<Ty>> {
    if let EK::Copy(p) | EK::Move(p) = &x.kind {
        Some(p)
    } else {
        None
    }
}
