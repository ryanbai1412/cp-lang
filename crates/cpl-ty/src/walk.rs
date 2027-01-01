//! The one structural walk over a type: what each [`Ty`] variant holds, matched once and
//! exhaustively, so a fold over types names only the variants it treats specially and a new
//! variant is walked everywhere by adding it here.
use crate::ty::{CloRef, End, FnRef, SetTy, Ty};

/// Fold a value's layout, which can share fields or reach itself through a
/// closure. Unlike written type arguments, the children here come from the
/// stage's declarations or instances. Key by the entire instantiated type:
/// two nested uses of the same wrapper need not hold the same thing.
///
/// `cycle` is the analysis's answer on a back edge. The table lasts one
/// question, so a parameter bound or capture from another body cannot leak in.
/// For a fixed arity, growth strictly increases the size of the arguments.
/// Cache both numbers so peeling nested wrappers skips deep comparisons.
pub fn fold<T: Clone + Eq, A: Clone>(
    root: &T,
    cycle: A,
    measure: fn(&T) -> (usize, usize),
    grows: fn(&T, &T) -> bool,
    step: impl Fn(&T, &mut dyn FnMut(&T) -> A) -> A,
) -> A {
    struct Entry<T, A> {
        key: T,
        arity: usize,
        size: usize,
        answer: Option<A>,
    }
    fn visit<T: Clone + Eq, A: Clone>(
        t: &T,
        root: (&T, (usize, usize)),
        cycle: &A,
        measure: fn(&T) -> (usize, usize),
        grows: fn(&T, &T) -> bool,
        step: &impl Fn(&T, &mut dyn FnMut(&T) -> A) -> A,
        memo: &mut Vec<Entry<T, A>>,
    ) -> A {
        let (arity, size) = measure(t);
        let matches = |key: &T, (prev_arity, prev_size), active| {
            (arity == prev_arity && size == prev_size && key == t)
                || (active && (arity != prev_arity || size > prev_size) && grows(t, key))
        };
        if matches(root.0, root.1, true) {
            return cycle.clone();
        }
        if let Some(entry) = memo
            .iter()
            .find(|e| matches(&e.key, (e.arity, e.size), e.answer.is_none()))
        {
            return entry.answer.as_ref().unwrap_or(cycle).clone();
        }
        let i = memo.len();
        memo.push(Entry {
            key: t.clone(),
            arity,
            size,
            answer: None,
        });
        let answer = step(t, &mut |part| {
            visit(part, root, cycle, measure, grows, step, memo)
        });
        memo[i].answer = Some(answer.clone());
        answer
    }
    // A scalar root needs neither an allocation nor a clone.
    let mut memo = Vec::new();
    let key = (root, measure(root));
    step(root, &mut |part| {
        visit(part, key, &cycle, measure, grows, &step, &mut memo)
    })
}

/// A type or fn set directly inside a type.
#[derive(Clone, Copy, Debug)]
pub enum Part<'a> {
    Ty(&'a Ty),
    Set(&'a SetTy),
}

impl Ty {
    /// Generic fields can expand forever even before the recursive-field
    /// diagnostic is issued. A growing instantiation is a back edge too.
    /// Unwrapping a finite stack of the same wrapper shrinks its arguments.
    pub fn fold_layout<A: Clone>(
        &self,
        cycle: A,
        step: impl Fn(&Ty, &mut dyn FnMut(&Ty) -> A) -> A,
    ) -> A {
        fn size(t: &Ty) -> usize {
            let mut nodes = 1;
            t.each_part(&mut |part| {
                if let Part::Ty(child) = part {
                    nodes += size(child);
                }
            });
            nodes
        }
        let measure = |t: &Ty| {
            if let Ty::Struct(_, args, _) = t {
                (args.len(), args.iter().map(size).sum())
            } else {
                (0, 0)
            }
        };
        let grows = |t: &Ty, ancestor: &Ty| {
            matches!((t, ancestor),
            (Ty::Struct(s, args, _), Ty::Struct(a, prev, _)) if s == a && crate::ty::grew(args, prev))
        };
        fold(self, cycle, measure, grows, step)
    }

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
    fn peeling_wrappers_never_searches_for_an_ancestor_inside_a_smaller_type() {
        let depth = super::fold(
            &256usize,
            0,
            |n| (1, *n),
            |_, _| panic!("a shrinking argument cannot grow"),
            |n, visit| match n {
                0 => 0,
                _ => 1 + visit(&(n - 1)),
            },
        );
        assert_eq!(depth, 256);
    }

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
