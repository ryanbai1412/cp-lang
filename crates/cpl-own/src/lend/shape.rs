//! Lent marks on struct arguments and concrete fields (ownership.md 3b.1).
//! After ownership, a struct type can carry one layout per field after its
//! declared arguments. The suffix is absent whenever substitution suffices.
//! Only declared arguments participate in implementation selection.

use super::Cx;
use cpl_ty::ty::{SetTy, StructId, Subst, Ty};

/// `t` with the lent marks `shape` (the same type, maybe written otherwise) has.
pub(super) fn mark_lent(t: &Ty, shape: &Ty) -> Ty {
    match (t, shape) {
        (Ty::Lent(_), _) => t.clone(),
        (_, Ty::Lent(s)) => Ty::Lent(Box::new(mark_lent(t, s))),
        (Ty::Struct(d, ts, ss), Ty::Struct(e, us, _)) if d == e => {
            Ty::Struct(*d, combine(ts, us), ss.clone())
        }
        (other, _) => other.clone(),
    }
}

/// The longer side can carry the concrete layouts of fields after the
/// declared arguments. A layout added on either path survives the join.
fn combine(a: &[Ty], b: &[Ty]) -> Vec<Ty> {
    let mut out: Vec<_> = a.iter().zip(b).map(|(x, y)| mark_lent(x, y)).collect();
    let longer = if a.len() > b.len() { a } else { b };
    out.extend_from_slice(&longer[out.len()..]);
    out
}

impl dyn Cx + '_ {
    /// The lent marks a read param's written type `decl` takes from argument type `t` beyond its
    /// own (ownership.md 3b.1): `decl` with them, or `None` where `t` adds none below the whole. A
    /// type argument carries marks shared by input and result. An owned result
    /// keeps its argument unmarked where only the input borrows.
    pub(super) fn lent_shape(&self, decl: &Ty, t: &Ty, owned: bool) -> Option<Ty> {
        let decl = decl.unlent();
        let t = t.unlent();
        if !has_marks(t) || decl == t {
            return None;
        }
        let shape = self.lent_marks(decl, t, owned);
        (shape != *decl).then_some(shape)
    }

    /// `decl` with the lent marks `t` holds where `decl` writes a type of its own.
    fn lent_marks(&self, decl: &Ty, t: &Ty, owned: bool) -> Ty {
        if matches!(decl, Ty::Lent(_)) || !owned && matches!(decl, Ty::Param(_)) {
            return decl.clone();
        }
        match (decl, t) {
            (d, Ty::Lent(s)) => Ty::Lent(Box::new(self.lent_marks(d, s, owned))),
            (Ty::Struct(d, ts, ss), Ty::Struct(e, us, _)) if d == e => {
                // Rebuild the fields in the callee's parameter space. Copying the
                // caller's fields would also copy its generic parameter numbers.
                let n = self.struct_arity(*d);
                let mut args: Vec<_> = ts
                    .iter()
                    .zip(us)
                    .take(n)
                    .map(|(a, b)| self.lent_marks(a, b, owned))
                    .collect();
                if us.len() > n {
                    let sub = Subst {
                        tys: &args,
                        sets: ss,
                    };
                    let fields: Vec<_> = self
                        .fields(*d)
                        .iter()
                        .zip(&us[n..])
                        .map(|((_, f), shape)| self.lent_marks(&sub.ty(f), shape, owned))
                        .collect();
                    args.extend(fields);
                }
                Ty::Struct(*d, args, ss.clone())
            }
            (d, _t) => d.clone(),
        }
    }

    /// Layout arguments exist only in lowered IR. Impl selection sees the
    /// declared arguments and none of the marks in them.
    pub(super) fn strip_lent(&self, t: &Ty) -> Ty {
        match t {
            Ty::Lent(e) => self.strip_lent(e),
            Ty::Struct(d, ts, ss) => Ty::Struct(
                *d,
                ts.iter()
                    .take(self.struct_arity(*d))
                    .map(|t| self.strip_lent(t))
                    .collect(),
                ss.clone(),
            ),
            other => other.clone(),
        }
    }

    pub(super) fn field_ty(&self, d: StructId, ts: &[Ty], ss: &[SetTy], i: usize) -> Option<Ty> {
        let (_, field) = self.fields(d).get(i)?;
        Some(field_layout(
            field,
            ts.get(self.struct_arity(d) + i),
            &Subst { tys: ts, sets: ss },
        ))
    }

    /// Marking a type argument affects every field that mentions it.
    /// Only a dedicated argument can carry a single field's borrow.
    pub(super) fn independent_slot(&self, d: StructId, i: usize) -> bool {
        let fields = self.fields(d);
        let Some((_, Ty::Param(k))) = fields.get(i) else {
            return false;
        };
        let mut others = std::collections::BTreeSet::new();
        for (j, (_, ty)) in fields.iter().enumerate() {
            if j != i {
                cpl_ty::ty::params_in(ty, &mut others);
            }
        }
        !others.contains(k)
    }

    /// Usually a field's layout follows a type parameter. If the declaration
    /// fixes the borrowed part itself, specialize this record's fields in
    /// declaration order, keeping the source arguments as a separate prefix.
    pub(super) fn bind_field(
        &self,
        d: StructId,
        ts: &mut Vec<Ty>,
        ss: &[SetTy],
        i: usize,
        value: &Ty,
    ) -> bool {
        if !has_marks(value) {
            return false;
        }
        let fields = self.fields(d);
        let Some((_, field)) = fields.get(i) else {
            return false;
        };
        let arity = self.struct_arity(d);
        let changed = self.rebind(field, value, ts);
        let sub = Subst { tys: ts, sets: ss };
        let mut layout = field_layout(field, ts.get(arity + i), &sub);
        let extra = self.merge_marks(&mut layout, value.unlent());
        if !extra && (!changed || ts.len() == arity) {
            return changed;
        }
        // A rebound argument can change several fields. Rebuild each from
        // its declaration and preserve any marks specific to that field.
        let mut shapes: Vec<_> = fields
            .iter()
            .enumerate()
            .map(|(j, (_, f))| field_layout(f, ts.get(arity + j), &sub))
            .collect();
        shapes[i] = layout;
        ts.truncate(arity);
        ts.extend(shapes);
        true
    }

    /// Different writes can mark different parts of a single type argument.
    /// Keep every mark already required by an earlier write.
    pub(super) fn merge_marks(&self, slot: &mut Ty, value: &Ty) -> bool {
        if slot == value || !has_marks(value) || self.strip_lent(slot) != self.strip_lent(value) {
            return false;
        }
        let marked = mark_lent(slot, value);
        if marked == *slot {
            return false;
        }
        *slot = marked;
        true
    }

    /// Bind type parameter `k` of `decl` to `arg`'s lent form where `arg` is `targs[k]` lent.
    /// Report any added mark, including a whole parameter: in a field like
    /// `List<Slice<B>>` that parameter is a nested part of the owner.
    pub(super) fn rebind(&self, decl: &Ty, arg: &Ty, targs: &mut [Ty]) -> bool {
        if let Ty::Param(k) = decl {
            return targs.get_mut(*k).is_some_and(|t| self.merge_marks(t, arg));
        }
        if let (Ty::Lent(t), Ty::Lent(u)) = (decl, arg) {
            return self.rebind(t, u, targs);
        }
        let mut changed = false;
        if let (Ty::Struct(d, ts, _), Ty::Struct(e, us, _)) = (decl, arg) {
            if d == e {
                for (t, u) in ts.iter().zip(us) {
                    changed |= self.rebind(t, u, targs);
                }
            }
        }
        changed
    }
}

/// Nested marks occur in struct arguments and field layouts.
pub(crate) fn has_marks(t: &Ty) -> bool {
    matches!(t, Ty::Lent(_)) || matches!(t, Ty::Struct(_, args, _) if args.iter().any(has_marks))
}

fn field_layout(field: &Ty, shape: Option<&Ty>, sub: &Subst<'_>) -> Ty {
    let written = sub.ty(field);
    match shape {
        Some(shape) => mark_lent(&written, shape),
        None => written,
    }
}
