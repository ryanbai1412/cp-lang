//! The lent shape a call gives a read param's written type (ownership.md 3b.1).

use cpl_next_ty::ty::Ty;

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
