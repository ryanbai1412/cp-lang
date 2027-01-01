//! The order of the IR's keys; the order itself and the ids' is `cpl_ty::order`.
use crate::ir::FuncKey;
use crate::prog::{CTy, InstKey};
pub use cpl_ty::order::{sort_in, Keys, Ordered};
use std::cmp::Ordering;

impl Ordered for FuncKey {
    fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, k: &K) -> Ordering {
        let rank = |f: &FuncKey| match f {
            FuncKey::Main => 0,
            FuncKey::Case => 1,
            FuncKey::Decl(_) => 2,
            FuncKey::Ctx(..) => 3,
            FuncKey::Lent(..) => 4,
            FuncKey::Lambda(_) => 5,
            FuncKey::Const(_) => 6,
        };
        match (self, o) {
            (FuncKey::Decl(a), FuncKey::Decl(b)) => a.cmp_in(b, k),
            (FuncKey::Ctx(a, x), FuncKey::Ctx(b, y))
            | (FuncKey::Lent(a, x), FuncKey::Lent(b, y)) => a.cmp_in(b, k).then_with(|| x.cmp(y)),
            (FuncKey::Lambda(a), FuncKey::Lambda(b)) => a.cmp_in(b, k),
            (FuncKey::Const(a), FuncKey::Const(b)) => a.cmp(b),
            _ => rank(self).cmp(&rank(o)),
        }
    }
}

impl Ordered for CTy {
    fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, k: &K) -> Ordering {
        use CTy::*;
        let rank = |t: &CTy| match t {
            Int => 0,
            Bool => 1,
            Char => 2,
            U64 => 3,
            I128 => 4,
            F64 => 5,
            Unit => 6,
            Raw(_) => 7,
            Ref(_) => 8,
            Lent(_) => 9,
            Struct(..) => 10,
            Fn(..) => 11,
            Clo(_) => 12,
            Dom(_) => 13,
            Range(..) => 14,
            RangeTo(..) => 15,
            Const(_) => 16,
            Error => 17,
            Packed(_) => 18,
        };
        match (self, o) {
            (Raw(a), Raw(b)) | (Ref(a), Ref(b)) | (Lent(a), Lent(b)) => a.cmp_in(b, k),
            (Struct(s, a, x), Struct(t, b, y)) => (s.cmp_in(t, k))
                .then_with(|| a.cmp_in(b, k))
                .then_with(|| a.fields().cmp_in(b.fields(), k))
                .then_with(|| x.cmp_in(y, k)),
            (Fn(a, r, x), Fn(b, q, y)) => (a.cmp_in(b, k))
                .then_with(|| r.cmp_in(q, k))
                .then_with(|| x.cmp_in(y, k)),
            (Clo(a), Clo(b)) => a.cmp_in(b, k),
            (Dom(a), Dom(b)) => a.cmp(b),
            (Range(a, b), Range(c, d)) => (a, b).cmp(&(c, d)),
            (RangeTo(a, f, x, y), RangeTo(b, g, z, w)) => (a.cmp_in(b, k))
                .then_with(|| f.cmp_in(g, k))
                .then_with(|| (x, y).cmp(&(z, w))),
            (Const(a), Const(b)) => a.cmp(b),
            (Packed(a), Packed(b)) => a.cmp(b),
            _ => rank(self).cmp(&rank(o)),
        }
    }
}

impl Ordered for InstKey {
    fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, k: &K) -> Ordering {
        (self.func.cmp_in(&o.func, k))
            .then_with(|| self.targs.cmp_in(&o.targs, k))
            .then_with(|| self.sets.cmp_in(&o.sets, k))
            .then_with(|| self.checks.cmp(&o.checks))
    }
}
