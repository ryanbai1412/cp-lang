//! Give mutable bindings and their initializers the layout their writes
//! require. A new mark requests another forward walk of this body only.
use super::{mark_lent, rebind, strip_lent, Fr, Lw};
use cpl_ir::ir::{Arg, Expr, Place, Target, EK};
use cpl_ty::ty::{FnRef, Subst, TraitId, Ty};

impl Lw<'_> {
    /// A trait write (including a comprehension's implicit push) can tie
    /// a trait argument to a slot in Self. Follow the impl's equations.
    pub(super) fn trait_storage(
        &mut self,
        fr: &mut Fr,
        place: &Place<Ty>,
        tr: TraitId,
        head: &mut [Ty],
    ) {
        let [receiver, args @ ..] = head else { return };
        let written: Vec<_> = args.iter().map(strip_lent).collect();
        let Some(mut im) = self.d.impl_shape(tr, &strip_lent(receiver), &written) else {
            return;
        };
        let from_receiver = rebind(im.receiver, receiver, &mut im.binds);
        let mut stored = false;
        for (decl, arg) in im.args.iter().zip(args.iter()) {
            stored |= rebind(decl, arg, &mut im.binds);
        }
        let sub = Subst {
            tys: &im.binds,
            sets: &[],
        };
        if from_receiver {
            for (decl, arg) in im.args.iter().zip(args) {
                *arg = mark_lent(arg, &sub.ty(decl));
            }
        }
        if stored {
            let expected = sub.ty(im.receiver);
            *receiver = mark_lent(receiver, &expected);
            self.stored_at(fr, place, receiver);
        }
    }

    /// A fresh element constructed before the container's first write
    /// takes the layout of the slot the call fills.
    pub(super) fn inputs(
        &mut self,
        fr: &mut Fr,
        params: &[Ty],
        slots: &[Ty],
        args: &mut [Arg<Ty>],
    ) {
        let sub = Subst {
            tys: slots,
            sets: &[],
        };
        for (param, arg) in params.iter().zip(args) {
            if let Arg::Value(v) = arg {
                self.value(fr, v, &sub.ty(param), false);
            }
        }
    }

    /// A generic write can fill a container after its creation. Its layout
    /// follows the same substitution as the callee's mutable parameter.
    /// The caller owns the container even when an element holds a borrow.
    pub(super) fn mutated(&mut self, fr: &mut Fr, params: &[Ty], f: &FnRef, args: &[Arg<Ty>]) {
        let sub = Subst {
            tys: &f.targs,
            sets: &f.sets,
        };
        for (param, arg) in params.iter().zip(args) {
            if let Arg::Lend(place) = arg {
                self.stored_at(fr, place, &sub.ty(param));
            }
        }
    }

    /// Follow a write back to the owner through the declared field types.
    /// A type parameter can occur in several fields, or in a different
    /// order than the fields themselves.
    fn stored_at(&mut self, fr: &mut Fr, p: &Place<Ty>, expected: &Ty) {
        let slot = match p {
            Place::Local(l) if !fr.params.contains(l) => fr.locals.get_mut(*l),
            Place::Global(g) => self.globals.get_mut(*g),
            Place::Field(base, i) => {
                let Some(Ty::Struct(s, mut args, sets)) = self.place_ty(fr, base) else {
                    return;
                };
                if let Some((_, field)) = self.d.fields(s).get(*i) {
                    if rebind(field, expected, &mut args) {
                        self.stored_at(fr, base, &Ty::Struct(s, args, sets));
                    }
                }
                return;
            }
            Place::Local(_)
            | Place::Named(_)
            | Place::Slot(..)
            | Place::Walked(..)
            | Place::Through(_)
            | Place::Deref(_)
            | Place::Variant(..) => None,
        };
        if let Some(slot) = slot {
            if slot != expected && strip_lent(expected) == strip_lent(slot) {
                let marked = mark_lent(slot, expected.unlent());
                if marked != *slot {
                    fr.storage_changed = true;
                    *slot = marked;
                }
            }
        }
    }

    pub(super) fn initializer(&mut self, fr: &mut Fr, place: &Place<Ty>, v: &mut Expr<Ty>) {
        if fr.revisit {
            if let Some(t) = self.place_ty(fr, place) {
                self.value(fr, v, &t, false);
            }
        }
    }

    /// Only a fresh value or its construction temporary can take a
    /// destination's layout. A named source has its own lifetime and layout.
    fn value(&mut self, fr: &mut Fr, v: &mut Expr<Ty>, slot: &Ty, field: bool) {
        let t = mark_lent(&v.ty, slot);
        if t == v.ty || strip_lent(&v.ty) != strip_lent(slot) {
            return;
        }
        let whole = matches!(t, Ty::Lent(_)) && !matches!(v.ty, Ty::Lent(_));
        match &mut v.kind {
            EK::Copy(Place::Local(x)) if !whole && fr.temps.get(*x).copied().unwrap_or(true) => {
                self.stored_at(fr, &Place::Local(*x), slot);
            }
            EK::Copy(Place::Global(g))
                if !whole && self.decls.get(*g).is_some_and(|d| d.row.temp) =>
            {
                self.stored_at(fr, &Place::Global(*g), slot);
            }
            EK::MakeStruct(xs) if !whole => {
                let Ty::Struct(s, ts, ss) = &t else {
                    return;
                };
                let sub = Subst { tys: ts, sets: ss };
                for (x, (_, f)) in xs.iter_mut().zip(self.d.fields(*s)) {
                    self.value(fr, x, &sub.ty(f), true);
                }
            }
            EK::Call(target, args, _) if !whole => {
                if !self.constructor(fr, target, args, &v.ty, &t) {
                    return;
                }
            }
            EK::Intr(op, ..) if op.untyped() && (field || !whole) => {}
            EK::Copy(_)
            | EK::Move(_)
            | EK::Pass(..)
            | EK::AddrOf(_)
            | EK::Lent(_)
            | EK::MakeStruct(_)
            | EK::MakeClosure(_)
            | EK::WalkBuild { .. }
            | EK::MakeUnion(..)
            | EK::Inject(_)
            | EK::Widen(_)
            | EK::Tag(_)
            | EK::Intr(..)
            | EK::Call(..)
            | EK::CallValue(..)
            | EK::Int(_)
            | EK::F64(_)
            | EK::Bool(_)
            | EK::Text(_)
            | EK::Unit
            | EK::Kept(..)
            | EK::TypeValue(_)
            | EK::DomLen(_)
            | EK::DomLo(_)
            | EK::DomHeld(_)
            | EK::DomCounted(_)
            | EK::HasBound(..) => return,
        }
        v.ty = t;
    }

    fn constructor(
        &self,
        fr: &Fr,
        target: &mut Target<Ty>,
        args: &mut [Arg<Ty>],
        written: &Ty,
        marked: &Ty,
    ) -> bool {
        match target {
            Target::Fn(f) => {
                let Some(sig) = self.sigs.sig(f.decl) else {
                    return false;
                };
                if args.is_empty() {
                    return rebind(&sig.ret, marked, &mut f.targs);
                }
                let mut required = f.targs.clone();
                if !rebind(&sig.ret, marked, &mut required) {
                    return false;
                }
                // A slice made on the source's last use would normally
                // move it in. If its slot also stores borrowed values,
                // keep that source in place for the lifetime of the slot.
                // Never turn a copy requested by lowering into a view.
                let mut bound = false;
                for (param, arg) in sig.params.iter().zip(args) {
                    let (Ty::Param(k), Arg::Value(v)) = (param, arg) else {
                        continue;
                    };
                    let EK::Pass(Place::Local(l), view, site) = &mut v.kind else {
                        continue;
                    };
                    if matches!(required.get(*k), Some(Ty::Lent(_)))
                        && fr.moved_in.contains(&(*l, *site))
                    {
                        *view = true;
                        f.targs[*k] = required[*k].clone();
                        bound = true;
                    }
                }
                bound
            }
            // Link binds the impl parameters by matching the marked Self
            // against the impl head. The trait arguments select the impl.
            Target::Trait {
                tr, self_ty, ret, ..
            } if self_ty == written && ret == written && self.d.list_literal() == Some(*tr) => {
                *self_ty = marked.clone();
                *ret = marked.clone();
                true
            }
            Target::Trait { .. } | Target::Value(_) | Target::Case | Target::Inst(_) => false,
        }
    }
}
