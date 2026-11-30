//! The order of ids, and of what holds them, read from the declarations rather than from an
//! id's number (contracts/02-declarations.md, "Ids"): which number a declaration got depends
//! on what was interned first, so it orders nothing.
use crate::ir::FuncKey;
use crate::prog::{CTy, InstKey};
use crate::ty::{
    AddedId, CloRef, End, FnId, FnRef, LambdaId, Member, SetTy, StructId, TraitId, Ty,
};
use std::cmp::Ordering;

/// Where each declaration was built: module order, then the order it is written in.
pub trait Keys {
    fn fn_place(&self, f: FnId) -> usize;
    fn struct_place(&self, s: StructId) -> usize;
    fn trait_place(&self, t: TraitId) -> usize;
}

/// A total order that reads ids through [`Keys`].
pub trait Ordered {
    fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, k: &K) -> Ordering;
}

pub fn sort_in<T: Ordered, K: Keys + ?Sized>(v: &mut [T], k: &K) {
    v.sort_by(|a, b| a.cmp_in(b, k));
}

macro_rules! plain {
    ($($t:ty),*) => {$(
        impl Ordered for $t {
            fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, _: &K) -> Ordering {
                self.cmp(o)
            }
        }
    )*};
}
plain!(i64, u32, usize, bool, crate::ty::DomId, crate::ty::ConstArg);

impl Ordered for FnId {
    fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, k: &K) -> Ordering {
        k.fn_place(*self).cmp(&k.fn_place(*o))
    }
}

impl Ordered for StructId {
    fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, k: &K) -> Ordering {
        k.struct_place(*self).cmp(&k.struct_place(*o))
    }
}

impl<T: Ordered> Ordered for [T] {
    fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, k: &K) -> Ordering {
        for (a, b) in self.iter().zip(o) {
            match a.cmp_in(b, k) {
                Ordering::Equal => {}
                c => return c,
            }
        }
        self.len().cmp(&o.len())
    }
}

impl<T: Ordered> Ordered for Vec<T> {
    fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, k: &K) -> Ordering {
        self[..].cmp_in(&o[..], k)
    }
}

impl<T: Ordered> Ordered for Box<T> {
    fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, k: &K) -> Ordering {
        (**self).cmp_in(&**o, k)
    }
}

impl<T: Ordered> Ordered for Option<T> {
    fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, k: &K) -> Ordering {
        match (self, o) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Less,
            (Some(_), None) => Ordering::Greater,
            (Some(a), Some(b)) => a.cmp_in(b, k),
        }
    }
}

impl Ordered for crate::ty::BodyOf {
    fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, k: &K) -> Ordering {
        use crate::ty::BodyOf::{Const, Fn, Top};
        let rank = |b: &Self| match b {
            Top => 0,
            Fn(_) => 1,
            Const(_) => 2,
        };
        match (self, o) {
            (Fn(a), Fn(b)) => a.cmp_in(b, k),
            (Const(a), Const(b)) => a.cmp(b),
            _ => rank(self).cmp(&rank(o)),
        }
    }
}

impl Ordered for LambdaId {
    fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, k: &K) -> Ordering {
        (self.owner.cmp_in(&o.owner, k)).then_with(|| (self.copy, self.n).cmp(&(o.copy, o.n)))
    }
}

impl Ordered for crate::ty::BodyRange {
    fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, k: &K) -> Ordering {
        (self.owner.cmp_in(&o.owner, k)).then_with(|| (self.copy, self.n).cmp(&(o.copy, o.n)))
    }
}

impl Ordered for crate::ty::RangeRef {
    fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, k: &K) -> Ordering {
        use crate::ty::RangeRef::{Body, Top};
        match (self, o) {
            (Top(a), Top(b)) => a.cmp(b),
            (Top(_), Body(_)) => Ordering::Less,
            (Body(_), Top(_)) => Ordering::Greater,
            (Body(a), Body(b)) => a.cmp_in(b, k),
        }
    }
}

impl Ordered for AddedId {
    fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, k: &K) -> Ordering {
        (self.owner.cmp_in(&o.owner, k)).then_with(|| (self.copy, self.n).cmp(&(o.copy, o.n)))
    }
}

impl Ordered for FuncKey {
    fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, k: &K) -> Ordering {
        let rank = |f: &FuncKey| match f {
            FuncKey::Main => 0,
            FuncKey::Case => 1,
            FuncKey::Decl(_) => 2,
            FuncKey::Ctx(..) => 3,
            FuncKey::Lambda(_) => 4,
            FuncKey::Const(_) => 5,
        };
        match (self, o) {
            (FuncKey::Decl(a), FuncKey::Decl(b)) => a.cmp_in(b, k),
            (FuncKey::Ctx(a, x), FuncKey::Ctx(b, y)) => a.cmp_in(b, k).then_with(|| x.cmp(y)),
            (FuncKey::Lambda(a), FuncKey::Lambda(b)) => a.cmp_in(b, k),
            (FuncKey::Const(a), FuncKey::Const(b)) => a.cmp(b),
            _ => rank(self).cmp(&rank(o)),
        }
    }
}

impl Ordered for End {
    fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, k: &K) -> Ordering {
        let rank = |e: &End| match e {
            End::Lit(_) => 0,
            End::Of(_) => 1,
            End::Global { .. } => 2,
        };
        match (self, o) {
            (End::Lit(a), End::Lit(b)) => a.cmp(b),
            (End::Of(a), End::Of(b)) => a.cmp_in(b, k),
            // An item's number has no meaning as an order, but it is the same in every load.
            (End::Global { id: a, within: x }, End::Global { id: b, within: y }) => {
                (a.0 .0, x).cmp(&(b.0 .0, y))
            }
            _ => rank(self).cmp(&rank(o)),
        }
    }
}

impl Ordered for Ty {
    fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, k: &K) -> Ordering {
        use Ty::*;
        let rank = |t: &Ty| match t {
            Int => 0,
            Range(..) => 1,
            RangeOf(_) => 2,
            AnyRange(_) => 3,
            RangeTo(..) => 4,
            RangeEnds { .. } => 5,
            Const(_) => 6,
            Bool => 7,
            Char => 8,
            U64 => 9,
            I128 => 10,
            F64 => 11,
            Unit => 12,
            Raw(_) => 13,
            Ref(_) => 14,
            Lent(_) => 15,
            Struct(..) => 16,
            Fn(..) => 17,
            Mut(_) => 18,
            Clo(_) => 19,
            Param(_) => 20,
            Dom(_) => 21,
            Var(_) => 22,
            Error => 23,
            Field(..) => 24,
        };
        match (self, o) {
            (Range(a, b), Range(c, d)) => (a, b).cmp(&(c, d)),
            (RangeOf(a), RangeOf(b)) => a.cmp_in(b, k),
            (AnyRange(a), AnyRange(b)) | (Param(a), Param(b)) | (Var(a), Var(b)) => a.cmp(b),
            (RangeTo(a, f, x, y), RangeTo(b, g, z, w)) => (a.cmp_in(b, k))
                .then_with(|| f.cmp_in(g, k))
                .then_with(|| (x, y).cmp(&(z, w))),
            (
                RangeEnds {
                    lo: a,
                    hi: b,
                    inclusive: i,
                },
                RangeEnds {
                    lo: c,
                    hi: d,
                    inclusive: j,
                },
            ) => (a.cmp_in(c, k))
                .then_with(|| b.cmp_in(d, k))
                .then_with(|| i.cmp(j)),
            (Const(a), Const(b)) => a.cmp(b),
            (Raw(a), Raw(b)) | (Ref(a), Ref(b)) | (Lent(a), Lent(b)) | (Mut(a), Mut(b)) => {
                a.cmp_in(b, k)
            }
            (Struct(s, a, x), Struct(t, b, y)) => (s.cmp_in(t, k))
                .then_with(|| a.cmp_in(b, k))
                .then_with(|| x.cmp_in(y, k)),
            (Fn(a, r, x), Fn(b, q, y)) => (a.cmp_in(b, k))
                .then_with(|| r.cmp_in(q, k))
                .then_with(|| x.cmp_in(y, k)),
            (Clo(a), Clo(b)) => a.cmp_in(b, k),
            (Field(a, i), Field(b, j)) => a.cmp_in(b, k).then_with(|| i.cmp(j)),
            (Dom(a), Dom(b)) => a.cmp(b),
            _ => rank(self).cmp(&rank(o)),
        }
    }
}

impl Ordered for SetTy {
    fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, k: &K) -> Ordering {
        use SetTy::*;
        let rank = |s: &SetTy| match s {
            Var(_) => 0,
            Param(_) => 1,
            AddedAt(_) => 2,
            RetSlot(_) => 3,
            Global(..) => 4,
            Closed(_) => 5,
        };
        match (self, o) {
            (Var(a), Var(b)) | (Param(a), Param(b)) | (RetSlot(a), RetSlot(b)) => a.cmp(b),
            (AddedAt(a), AddedAt(b)) => a.cmp_in(b, k),
            (Global(a, x), Global(b, y)) => (a, x).cmp(&(b, y)),
            (Closed(a), Closed(b)) => a.cmp_in(b, k),
            _ => rank(self).cmp(&rank(o)),
        }
    }
}

impl Ordered for Member {
    fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, k: &K) -> Ordering {
        match (self, o) {
            (Member::Clo(a), Member::Clo(b)) => a.cmp_in(b, k),
            (Member::Sub(a), Member::Sub(b)) => a.cmp_in(b, k),
            (Member::Clo(_), Member::Sub(_)) => Ordering::Less,
            (Member::Sub(_), Member::Clo(_)) => Ordering::Greater,
        }
    }
}

impl Ordered for FnRef {
    fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, k: &K) -> Ordering {
        (self.decl.cmp_in(&o.decl, k))
            .then_with(|| self.targs.cmp_in(&o.targs, k))
            .then_with(|| self.sets.cmp_in(&o.sets, k))
            .then_with(|| self.ctx.cmp(&o.ctx))
    }
}

impl Ordered for CloRef {
    fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, k: &K) -> Ordering {
        match (self, o) {
            (CloRef::Item(a), CloRef::Item(b)) => a.cmp_in(b, k),
            (CloRef::Lambda(a, x, s), CloRef::Lambda(b, y, t)) => (a.cmp_in(b, k))
                .then_with(|| x.cmp_in(y, k))
                .then_with(|| s.cmp_in(t, k)),
            (CloRef::Item(_), CloRef::Lambda(..)) => Ordering::Less,
            (CloRef::Lambda(..), CloRef::Item(_)) => Ordering::Greater,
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
        };
        match (self, o) {
            (Raw(a), Raw(b)) | (Ref(a), Ref(b)) | (Lent(a), Lent(b)) => a.cmp_in(b, k),
            (Struct(s, a, x), Struct(t, b, y)) => (s.cmp_in(t, k))
                .then_with(|| a.cmp_in(b, k))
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
            _ => rank(self).cmp(&rank(o)),
        }
    }
}

impl Ordered for InstKey {
    fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, k: &K) -> Ordering {
        (self.func.cmp_in(&o.func, k))
            .then_with(|| self.targs.cmp_in(&o.targs, k))
            .then_with(|| self.sets.cmp_in(&o.sets, k))
    }
}
