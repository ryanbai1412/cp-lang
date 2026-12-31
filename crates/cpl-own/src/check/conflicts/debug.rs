//! `cpl build` leaves `debug(x)` out of the C++ it writes, so `x` must change nothing:
//! a change would happen in `cpl run` and not on the judge (Rtrace.4).
use super::{named, uses_args, uses_of, Conflicts, Use};
use cpl_diag::codes;
use cpl_ir::ir::{Arg, Expr, Place, Target, EK};
use cpl_ty::roles::Role;
use cpl_ty::ty::Ty;
use std::collections::BTreeSet;

impl Conflicts<'_> {
    /// Keeps a call whose value lowering put in temp `l`, for a `debug` that reads it.
    pub(super) fn hoist(&mut self, l: usize, e: &Expr<Ty>) {
        let temp = self.f.temps.get(l).copied().unwrap_or(true);
        let from = copied(e)
            .and_then(|p| p.local())
            .and_then(|k| self.hoisted.get(&k));
        if let Some(e) = from.cloned().filter(|_| temp) {
            self.hoisted.insert(l, e);
        } else if temp && matches!(e.kind, EK::Call(..) | EK::CallValue(..)) {
            self.hoisted.insert(l, e.clone());
        }
    }

    /// Reports a call of the `@role(debug_line)` fn whose arguments write a variable, in place
    /// or through a call.
    pub(super) fn debug_changes(&mut self, site: u32, t: &Target<Ty>, args: &[Arg<Ty>]) {
        let debug = self.b.d.role_fn(Role::Debug);
        if !matches!(t, Target::Fn(r) if Some(r.decl) == debug) {
            return;
        }
        let mut uses = Vec::new();
        uses_args(args, &mut uses);
        for a in args {
            let Arg::Value(x) = a else { continue };
            for p in named(x).into_iter().chain(copied(x)) {
                let held = matches!(p, Place::Local(_)).then(|| p.local()).flatten();
                if let Some(e) = held.and_then(|l| self.hoisted.get(&l)) {
                    uses_of(e, &mut uses);
                }
            }
        }
        if uses.iter().any(|u| self.writes(u)) {
            let m = "`debug(..)` is left out of the C++ that `cpl build` writes, and its argument \
                     changes a variable: the program would do it in `cpl run` and not on the judge";
            self.err_as(codes::DEBUG_CHANGES, site, m.into());
        }
    }

    fn writes(&self, u: &Use) -> bool {
        match u {
            Use::Write(_) => true,
            Use::Read(_) => false,
            Use::Call(t) => (self.b.direct(t)).is_some_and(|k| {
                !self
                    .body_touch(&k, &[], &mut BTreeSet::new())
                    .writes
                    .is_empty()
            }),
            Use::CallValue(g) => !self.value(g).writes.is_empty(),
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
