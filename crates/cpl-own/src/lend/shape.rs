//! The lent shape a call gives a read param's written type (ownership.md 3b.1).

use cpl_ty::ty::Ty;

/// The lent marks a read param's written type `decl` takes from argument type `t` beyond its
/// own (ownership.md 3b.1): `decl` with them, or `None` where `t` adds none below the whole. A
/// type parameter's position takes none: its type argument carries them.
pub(super) fn lent_shape(decl: &Ty, t: &Ty) -> Option<Ty> {
    let unlent = |t: &Ty| match t {
        Ty::Lent(e) => (**e).clone(),
        t => t.clone(),
    };
    let decl = unlent(decl);
    let s = lent_marks(&decl, &unlent(t));
    (s != decl).then_some(s)
}

/// `decl` with the lent marks `t` holds where `decl` writes a type of its own.
fn lent_marks(decl: &Ty, t: &Ty) -> Ty {
    if matches!(decl, Ty::Param(_) | Ty::Lent(_)) {
        return decl.clone();
    }
    match (decl, t) {
        (d, Ty::Lent(s)) => Ty::Lent(Box::new(lent_marks(d, s))),
        (Ty::Struct(d, ts, ss), Ty::Struct(e, us, _)) if d == e && ts.len() == us.len() => {
            Ty::Struct(
                *d,
                ts.iter().zip(us).map(|(a, b)| lent_marks(a, b)).collect(),
                ss.clone(),
            )
        }
        (d, _t) => d.clone(),
    }
}

/// `t` with the lent marks `shape` (the same type, maybe written otherwise) has.
pub(super) fn mark_lent(t: &Ty, shape: &Ty) -> Ty {
    match (t, shape) {
        (Ty::Lent(_), _) => t.clone(),
        (_, Ty::Lent(s)) => Ty::Lent(Box::new(mark_lent(t, s))),
        (Ty::Struct(d, ts, ss), Ty::Struct(e, us, _)) if d == e && ts.len() == us.len() => {
            Ty::Struct(
                *d,
                ts.iter().zip(us).map(|(t, u)| mark_lent(t, u)).collect(),
                ss.clone(),
            )
        }
        (other, _) => other.clone(),
    }
}

/// The written type: `t` without the lent marks.
pub(super) fn strip_lent(t: &Ty) -> Ty {
    match t {
        Ty::Lent(e) => strip_lent(e),
        Ty::Struct(d, ts, ss) => Ty::Struct(*d, ts.iter().map(strip_lent).collect(), ss.clone()),
        other => other.clone(),
    }
}

/// Only struct arguments carry nested marks in a value's storage.
pub(crate) fn has_marks(t: &Ty) -> bool {
    matches!(t, Ty::Lent(_)) || matches!(t, Ty::Struct(_, args, _) if args.iter().any(has_marks))
}
