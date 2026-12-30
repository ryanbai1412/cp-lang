//! The one structural walk over a type: what each [`Ty`] variant holds, matched once and
//! exhaustively, so a fold over types names only the variants it treats specially and a new
//! variant is walked everywhere by adding it here.
use crate::ty::{CloRef, End, FnRef, SetTy, Ty};

/// A type or fn set directly inside a type.
#[derive(Clone, Copy, Debug)]
pub enum Part<'a> {
    Ty(&'a Ty),
    Set(&'a SetTy),
}

impl Ty {
    /// Calls `f` on each type and fn set directly inside this one, in written order: a
    /// closure's type and set arguments too, a range's `End::Of` types too.
    pub fn each_part<'a>(&'a self, f: &mut dyn FnMut(Part<'a>)) {
        match self {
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
            | Ty::Param(_)
            | Ty::Dom(_)
            | Ty::Var(_)
            | Ty::Error(_)
            | Ty::Hole => {}
            Ty::Raw(t)
            | Ty::Ref(t)
            | Ty::Lent(t)
            | Ty::Mut(t)
            | Ty::Lends(t)
            | Ty::RangeTo(t, ..)
            | Ty::Walked(t, _) => f(Part::Ty(t)),
            Ty::RangeEnds { lo, hi, .. } => {
                for e in [lo, hi] {
                    if let End::Of(t) = e {
                        f(Part::Ty(t));
                    }
                }
            }
            Ty::Struct(_, ts, ss) => {
                ts.iter().for_each(|t| f(Part::Ty(t)));
                ss.iter().for_each(|s| f(Part::Set(s)));
            }
            Ty::Fn(ps, r, s) => {
                ps.iter().chain([&**r]).for_each(|t| f(Part::Ty(t)));
                f(Part::Set(s));
            }
            Ty::Clo(c) => c.each_part(f),
        }
    }

    /// This type with each type directly inside it mapped by `ty` and each fn set by `set`,
    /// over the parts [`Ty::each_part`] visits.
    pub fn map_parts(
        &self,
        ty: &mut dyn FnMut(&Ty) -> Ty,
        set: &mut dyn FnMut(&SetTy) -> SetTy,
    ) -> Ty {
        let mut boxed = |t: &Ty| Box::new(ty(t));
        match self {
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
            | Ty::Param(_)
            | Ty::Dom(_)
            | Ty::Var(_)
            | Ty::Error(_)
            | Ty::Hole => self.clone(),
            Ty::Raw(t) => Ty::Raw(boxed(t)),
            Ty::Ref(t) => Ty::Ref(boxed(t)),
            Ty::Lent(t) => Ty::Lent(boxed(t)),
            Ty::Mut(t) => Ty::Mut(boxed(t)),
            Ty::Lends(t) => Ty::Lends(boxed(t)),
            Ty::RangeTo(t, m, lo, k) => Ty::RangeTo(boxed(t), *m, *lo, *k),
            Ty::Walked(t, w) => Ty::Walked(boxed(t), *w),
            Ty::RangeEnds { lo, hi, inclusive } => {
                let mut end = |e: &End| match e {
                    End::Of(t) => End::Of(Box::new(ty(t))),
                    End::Lit(_) | End::Global { .. } => e.clone(),
                };
                let (lo, hi) = (end(lo), end(hi));
                Ty::range_ends(lo, hi, *inclusive)
            }
            Ty::Struct(d, ts, ss) => Ty::Struct(
                *d,
                ts.iter().map(&mut *ty).collect(),
                ss.iter().map(set).collect(),
            ),
            Ty::Fn(ps, r, s) => {
                let ps = ps.iter().map(&mut *ty).collect();
                Ty::Fn(ps, Box::new(ty(r)), set(s))
            }
            Ty::Clo(c) => Ty::Clo(Box::new(c.map_parts(ty, set))),
        }
    }
}

impl CloRef {
    /// Calls `f` on each type and set argument, the lent marks' types too.
    pub fn each_part<'a>(&'a self, f: &mut dyn FnMut(Part<'a>)) {
        match self {
            CloRef::Item(r) => {
                (r.targs.iter().chain(r.lent.iter().flatten())).for_each(|t| f(Part::Ty(t)));
                r.sets.iter().for_each(|s| f(Part::Set(s)));
            }
            CloRef::Lambda(_, ts, ss) => {
                ts.iter().for_each(|t| f(Part::Ty(t)));
                ss.iter().for_each(|s| f(Part::Set(s)));
            }
        }
    }

    /// This closure with each type argument mapped by `ty` and each set argument by `set`.
    pub fn map_parts(
        &self,
        ty: &mut dyn FnMut(&Ty) -> Ty,
        set: &mut dyn FnMut(&SetTy) -> SetTy,
    ) -> CloRef {
        match self {
            CloRef::Item(r) => CloRef::Item(FnRef {
                decl: r.decl,
                targs: r.targs.iter().map(&mut *ty).collect(),
                sets: r.sets.iter().map(set).collect(),
                ctx: r.ctx,
                lent: (r.lent.iter()).map(|t| t.as_ref().map(&mut *ty)).collect(),
            }),
            CloRef::Lambda(id, ts, ss) => CloRef::Lambda(
                *id,
                ts.iter().map(&mut *ty).collect(),
                ss.iter().map(set).collect(),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::ty::{map_slots, params_in, SetTy, Ty};
    use std::collections::BTreeSet;

    #[test]
    fn every_wrapping_variant_is_walked_into() {
        let p = || Box::new(Ty::Param(0));
        for t in [Ty::Walked(p(), 1), Ty::Lent(p()), Ty::Lends(p())] {
            let mut out = BTreeSet::new();
            params_in(&t, &mut out);
            assert_eq!(out, BTreeSet::from([0]), "{t:?}");
        }
    }

    #[test]
    fn a_result_slot_under_a_lent_fn_is_replaced() {
        let f = Ty::Fn(vec![], Box::new(Ty::Int), SetTy::RetSlot(0));
        let got = map_slots(&Ty::Lent(Box::new(f)), &|_| SetTy::Open);
        let want = Ty::Lent(Box::new(Ty::Fn(vec![], Box::new(Ty::Int), SetTy::Open)));
        assert_eq!(got, want);
    }
}
