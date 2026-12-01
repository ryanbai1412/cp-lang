//! A scope's generic bodies as own's walk sees them (R7): each fn's lowered body and the
//! lambdas it makes, by key. What a type parameter holds is its caller's to know (R05.5.3).

use crate::inputs::Cx;
use crate::shape::{Kind, Shape};
use cpl_next_ir::ir::{Expr, Func, FuncKey, Target};
use cpl_next_ty::ty::{CloRef, FnRef, Holds, Subst, Ty};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct Bodies<'a> {
    pub d: &'a dyn Cx,
    pub funcs: Vec<&'a Func<Ty>>,
    index: BTreeMap<FuncKey, usize>,
    globals: Vec<Ty>,
    rows: &'a [cpl_next_ir::ir::GlobalRow],
    main: usize,
    /// The type parameters plain in the body being walked (`Cx::copy_params`, R05.2.4).
    copy: std::cell::RefCell<BTreeSet<usize>>,
}

impl<'a> Bodies<'a> {
    pub fn new(
        d: &'a dyn Cx,
        funcs: Vec<&'a Func<Ty>>,
        globals: Vec<Ty>,
        rows: &'a [cpl_next_ir::ir::GlobalRow],
    ) -> Self {
        let mut index = BTreeMap::new();
        for (i, f) in funcs.iter().enumerate() {
            index.entry(f.key.clone()).or_insert(i);
        }
        let main = (funcs.iter().position(|f| f.key == FuncKey::Main)).unwrap_or(usize::MAX);
        Bodies {
            d,
            funcs,
            index,
            globals,
            rows,
            main,
            copy: Default::default(),
        }
    }
    fn of_fn(&self, r: &FnRef) -> Option<usize> {
        self.index.get(&FuncKey::Decl(r.decl)).copied()
    }
    fn captures(&self, i: usize) -> Vec<Ty> {
        let f = self.funcs[i];
        (f.params[..f.n_captures].iter())
            .map(|(l, _)| f.locals[*l].clone())
            .collect()
    }
    fn holds(&self, t: &Ty, depth: usize) -> Holds {
        let most = |ts: Vec<Ty>| {
            (ts.iter().map(|t| self.holds(t, depth + 1)))
                .max()
                .unwrap_or(Holds::Nothing)
        };
        match t {
            Ty::Raw(_) => Holds::Storage,
            _ if depth >= 16 => Holds::Storage,
            Ty::Int
            | Ty::Range(..)
            | Ty::RangeOf(_)
            | Ty::AnyRange(_)
            | Ty::RangeTo(..)
            | Ty::RangeEnds { .. }
            | Ty::Const(_)
            | Ty::Bool
            | Ty::Char
            | Ty::U64
            | Ty::I128
            | Ty::F64
            | Ty::Unit
            | Ty::Dom(_) => Holds::Nothing,
            Ty::Mut(t) => self.holds(t, depth),
            Ty::Struct(..) => most(self.parts(t)),
            Ty::Clo(c) => match (self.closure(t), &**c) {
                (Some(i), _) => most(self.captures(i)),
                (None, CloRef::Item(_)) => Holds::Nothing,
                (None, CloRef::Lambda(..)) => Holds::Storage,
            },
            // A fn value is plain (R1); what it lends are its captures, walked where it is made.
            Ty::Fn(..) => Holds::Nothing,
            Ty::Param(k) if self.copy.borrow().contains(k) => Holds::Nothing,
            // A type parameter is a heap value in its generic body (R05.2.4).
            Ty::Param(_) => Holds::Storage,
            Ty::Ref(_) | Ty::Lent(_) | Ty::Field(..) | Ty::Var(_) | Ty::Error => Holds::Address,
        }
    }

    /// Whether a value of `t` can lend nothing: plain, with no fn value whose captures could.
    fn lends_nothing(&self, t: &Ty, depth: usize) -> bool {
        if let Ty::Fn(..) | Ty::Clo(_) = t {
            self.captures_nothing(t)
        } else if let Ty::Mut(t) = t {
            self.lends_nothing(t, depth)
        } else if let (Ty::Struct(..), true) = (t, depth < 16) {
            (self.parts(t).iter()).all(|t| self.lends_nothing(t, depth + 1))
        } else {
            self.plain(t)
        }
    }
}

impl Shape<Ty> for Bodies<'_> {
    fn get(&self, i: usize) -> Option<&Func<Ty>> {
        self.funcs.get(i).copied()
    }
    fn len(&self) -> usize {
        self.funcs.len()
    }
    fn main(&self) -> usize {
        self.main
    }
    fn global(&self, g: usize) -> Option<&Ty> {
        self.globals.get(g)
    }
    fn plain(&self, t: &Ty) -> bool {
        self.holds(t, 0) == Holds::Nothing
    }
    fn plain_keep(&self, t: &Target<Ty>, k: usize) -> bool {
        let Target::Fn(r) = t else { return false };
        let s = Subst {
            tys: &r.targs,
            sets: &r.sets,
        };
        // Lent only through type parameters, each plain at this call (decision 758).
        (self.d.lends_through(r.decl, k)).is_some_and(|ps| {
            !ps.is_empty()
                && ps
                    .iter()
                    .all(|p| self.lends_nothing(&s.ty(&Ty::Param(*p)), 0))
        })
    }
    fn plain_items(&self, t: &Target<Ty>) -> bool {
        let Target::Fn(r) = t else { return false };
        let s = Subst {
            tys: &r.targs,
            sets: &r.sets,
        };
        let f = self
            .funcs
            .iter()
            .find(|f| f.key.decl() == Some(r.decl) && f.n_captures == 0);
        f.and_then(|f| f.region.as_ref())
            .is_some_and(|(lend, t)| !lend && self.lends_nothing(&s.ty(t), 0))
    }
    fn enter(&self, i: usize) {
        // A closure's types are its maker's: the decl whose body made it names its parameters.
        let mut at = self.funcs.get(i).copied();
        let mut f = None;
        for _ in 0..self.funcs.len() {
            let Some(g) = at else { break };
            if let Some(d) = g.key.decl() {
                f = Some(d);
                break;
            }
            let maker = g.maker.as_ref();
            at = maker.and_then(|m| self.funcs.iter().copied().find(|h| &h.key == m));
        }
        *self.copy.borrow_mut() = f.map(|f| self.d.copy_params(f)).unwrap_or_default();
    }
    fn copied(&self, t: &Ty) -> bool {
        self.holds(t, 0) != Holds::Storage
    }
    fn stores(&self, t: &Ty) -> bool {
        self.holds(t, 0) == Holds::Storage
    }
    fn parts(&self, t: &Ty) -> Vec<Ty> {
        let Ty::Struct(s, tys, sets) = t else {
            return vec![];
        };
        let at = Subst { tys, sets };
        let mut out: Vec<Ty> = (self.d.fields(*s).iter()).map(|(_, t)| at.ty(t)).collect();
        let payload = |p| Ty::Struct(p, tys.clone(), Vec::new());
        out.extend(self.d.payloads(*s).into_iter().map(payload));
        out
    }
    fn kind<'t>(&self, t: &'t Ty) -> Kind<'t, Ty> {
        match t {
            Ty::Int
            | Ty::Bool
            | Ty::Char
            | Ty::U64
            | Ty::I128
            | Ty::F64
            | Ty::Unit
            | Ty::Dom(_) => Kind::Scalar,
            Ty::Lent(_) | Ty::Ref(_) => Kind::View,
            Ty::Fn(..) | Ty::Clo(_) => Kind::FnValue,
            Ty::Struct(s, ..) => Kind::Struct(*s),
            Ty::Raw(t) => Kind::Raw(t),
            Ty::Mut(t) => self.kind(t),
            _ => Kind::Other,
        }
    }
    fn captures_nothing(&self, t: &Ty) -> bool {
        match t {
            Ty::Clo(c) => match (self.closure(t), &**c) {
                (Some(i), _) => self.funcs[i].n_captures == 0,
                (None, c) => matches!(c, CloRef::Item(_)),
            },
            _ => false,
        }
    }
    fn direct(&self, t: &Target<Ty>) -> Option<usize> {
        match t {
            Target::Fn(r) => self.of_fn(r),
            _ => None,
        }
    }
    fn callees(&self, t: &Target<Ty>, f: Option<&Expr<Ty>>) -> Vec<usize> {
        match (self.direct(t), f.map(|e| &e.ty)) {
            (Some(i), _) => vec![i],
            (None, Some(t @ Ty::Clo(_))) => self.closure(t).into_iter().collect(),
            _ => vec![],
        }
    }
    fn declared(&self, i: usize, l: usize) -> cpl_next_ir::ir::Declared {
        let fields = |s| (self.d.fields(s).iter()).map(|(_, t)| t.clone()).collect();
        let mut d = (self.funcs.get(i).and_then(|f| f.locals.get(l)))
            .map_or_else(Default::default, |t| {
                cpl_next_ir::ir::Declared::of(t, &fields)
            });
        d.param_fields.clear();
        d
    }
    fn named(&self, n: &cpl_next_ir::whole::Named) -> Option<usize> {
        let cpl_next_ir::whole::Named::Top(t) = n else {
            return None;
        };
        self.rows.iter().position(|r| r.binds == Some(*t))
    }
    fn closure(&self, t: &Ty) -> Option<usize> {
        let Ty::Clo(c) = t else { return None };
        match &**c {
            CloRef::Item(r) => self.of_fn(r),
            CloRef::Lambda(id, ..) => self.index.get(&FuncKey::Lambda(*id)).copied(),
        }
    }
}
