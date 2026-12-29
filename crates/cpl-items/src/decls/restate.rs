//! An impl's fn restates its trait's signature. Its written types can't name closure sets, so
//! each open one is the trait's at the same place: the impl's fn has its impl's sets, then the
//! trait fn's, where link looks for them (R08.1.2, decision 785).

use cpl_ty::ty::{End, SetTy, Ty};

use super::{Msg, SourceId};

/// The type an impl's fn writes where its trait fn has `t`, the sets from `outer_sets` on
/// being its own; `t` itself, with an E0302 at `at`, where the two differ.
pub(super) fn ty(
    w: Ty,
    t: Option<&Ty>,
    outer_sets: usize,
    at: SourceId,
    what: &dyn Fn() -> String,
    errors: &mut Vec<Msg>,
) -> Ty {
    let Some(t) = t else { return w };
    let open = |s: &SetTy| match s {
        SetTy::Param(k) => *k >= outer_sets,
        SetTy::Open => true,
        SetTy::Var(_) => false,
        SetTy::RetSlot(_) => true,
        SetTy::AddedAt(_) | SetTy::Global(..) | SetTy::Closed(_) => false,
    };
    restated(&w, t, &open).unwrap_or_else(|| {
        let text = format!(
            "{} is not the type its trait's fn gives it (R08.1.2)",
            what()
        );
        errors.push(Msg::at(
            at,
            Msg::verdict(cpl_diag::codes::TYPE_MISMATCH, text),
        ));
        t.clone()
    })
}

/// Written type `w` with each set it leaves open (`open`) taken from the trait's `t` at the
/// same place; `None` where the two name different types.
fn restated(w: &Ty, t: &Ty, open: &dyn Fn(&SetTy) -> bool) -> Option<Ty> {
    let set = |w: &SetTy, t: &SetTy| match open(w) {
        true => t.clone(),
        false => w.clone(),
    };
    let one = |w: &Ty, t: &Ty| restated(w, t, open).map(Box::new);
    let all = |ws: &[Ty], ts: &[Ty]| -> Option<Vec<Ty>> {
        (ws.iter().zip(ts))
            .map(|(w, t)| restated(w, t, open))
            .collect()
    };
    Some(match (w, t) {
        (Ty::Struct(a, ws, wss), Ty::Struct(b, ts, tss))
            if a == b && ws.len() == ts.len() && wss.len() == tss.len() =>
        {
            let sets = wss.iter().zip(tss).map(|(w, t)| set(w, t)).collect();
            Ty::Struct(*a, all(ws, ts)?, sets)
        }
        (Ty::Fn(wp, wr, ws), Ty::Fn(tp, tr, ts)) if wp.len() == tp.len() => {
            Ty::Fn(all(wp, tp)?, one(wr, tr)?, set(ws, ts))
        }
        (Ty::Raw(w), Ty::Raw(t)) => Ty::Raw(one(w, t)?),
        (Ty::Ref(w), Ty::Ref(t)) => Ty::Ref(one(w, t)?),
        (Ty::Lent(w), Ty::Lent(t)) => Ty::Lent(one(w, t)?),
        (Ty::Mut(w), Ty::Mut(t)) => Ty::Mut(one(w, t)?),
        (Ty::Lends(w), Ty::Lends(t)) => Ty::Lends(one(w, t)?),
        // The trait's type in the impl's terms may still name what only the impl's fn fixes,
        // such as the trait fn's own type parameters.
        (w, t) => match (w == t || !fixed(t)) && !any(w, &|_| false, open) {
            true => w.clone(),
            false => return None,
        },
    })
}

/// Whether `t` names only types every impl agrees on.
fn fixed(t: &Ty) -> bool {
    let unfixed = |t: &Ty| {
        matches!(
            t,
            Ty::Param(_) | Ty::AnyRange(_) | Ty::Field(..) | Ty::Var(_) | Ty::Error(_)
        )
    };
    !any(t, &unfixed, &|_| false)
}

/// Whether `t` or a type inside it meets `ty`, or a set in it meets `set`.
fn any(t: &Ty, ty: &dyn Fn(&Ty) -> bool, set: &dyn Fn(&SetTy) -> bool) -> bool {
    let end = |e: &End| matches!(e, End::Of(t) if any(t, ty, set));
    ty(t)
        || match t {
            Ty::Raw(e) | Ty::Ref(e) | Ty::Lent(e) | Ty::Mut(e) | Ty::Lends(e) => any(e, ty, set),
            Ty::Field(e, _) | Ty::Walked(e, _) | Ty::RangeTo(e, ..) => any(e, ty, set),
            Ty::RangeEnds { lo, hi, .. } => end(lo) || end(hi),
            Ty::Struct(_, ts, ss) => ts.iter().any(|t| any(t, ty, set)) || ss.iter().any(set),
            Ty::Fn(ps, r, s) => ps.iter().any(|t| any(t, ty, set)) || any(r, ty, set) || set(s),
            Ty::Int
            | Ty::Range(..)
            | Ty::RangeOf(_)
            | Ty::AnyRange(_)
            | Ty::Const(_)
            | Ty::Bool
            | Ty::Char
            | Ty::U64
            | Ty::I128
            | Ty::F64
            | Ty::Unit
            | Ty::Clo(_)
            | Ty::Param(_)
            | Ty::Dom(_)
            | Ty::Var(_)
            | Ty::Error(_)
            | Ty::Hole => false,
        }
}
