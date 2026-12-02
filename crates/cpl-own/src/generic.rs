//! A scope's generic bodies as own's walk sees them (R7): each fn's lowered body and the
//! lambdas it makes, by key. What a type parameter holds is its caller's to know (R05.5.3).

use crate::inputs::Cx;
use crate::shape::{Kind, Shape};
use cpl_ir::ir::{Expr, Func, FuncKey, Target, EK};
use cpl_ty::ty::{CloRef, FnId, FnRef, Holds, SetTy, Subst, Ty};
use std::collections::{BTreeMap, BTreeSet};

/// The fn values put in each global's sets, by (global, set).
type Fed = BTreeMap<(usize, usize), Vec<Ty>>;

pub(crate) struct Bodies<'a> {
    pub d: &'a dyn Cx,
    /// Where the checks say their decisions (`--log own`).
    pub log: cpl_base::log::Log<'a>,
    pub funcs: Vec<&'a Func<Ty>>,
    index: BTreeMap<FuncKey, usize>,
    globals: Vec<Ty>,
    rows: &'a [cpl_ir::ir::GlobalRow],
    main: usize,
    /// The type parameters plain in the body being walked (`Cx::copy_params`, R05.2.4).
    copy: std::cell::RefCell<BTreeSet<usize>>,
    /// Whether each lambda body's result borrows what it uses, once asked (R05.10.18).
    pub lends: std::cell::RefCell<BTreeMap<usize, bool>>,
    /// The fn values the bodies put in each global's sets, once asked (R05.10.17).
    fed: std::cell::RefCell<Option<Fed>>,
    /// Whether each global's set holds a fn whose result borrows, once asked (R05.10.18).
    pub set_lends: std::cell::RefCell<BTreeMap<(usize, usize), bool>>,
}

impl<'a> Bodies<'a> {
    /// Whether body `j` is the file's top-level code or a lambda written in it: only these name
    /// the program's global slots, as any other body's are its own (a fn names a top-level value
    /// by key, R02.10.3).
    pub(crate) fn top_code(&self, j: usize) -> bool {
        let f = self.funcs[j];
        if matches!(f.key, FuncKey::Main | FuncKey::Case) {
            return true;
        }
        match &f.maker {
            Some(FuncKey::Main | FuncKey::Case) => true,
            Some(k @ FuncKey::Lambda(_)) => self.index.get(k).is_some_and(|&i| self.top_code(i)),
            Some(FuncKey::Decl(_) | FuncKey::Ctx(..) | FuncKey::Lent(..) | FuncKey::Const(_))
            | None => false,
        }
    }
    /// The declared fn `t` calls: a trait method's own declaration for a bound's call.
    pub(crate) fn decl_of(&self, t: &Target<Ty>) -> Option<FnId> {
        match t {
            Target::Fn(r) => Some(r.decl),
            Target::Trait { tr, method, .. } => self.d.trait_method(*tr, *method),
            Target::Case | Target::Inst(_) | Target::Value(_) => None,
        }
    }
    pub fn new(
        d: &'a dyn Cx,
        log: cpl_base::log::Log<'a>,
        funcs: Vec<&'a Func<Ty>>,
        globals: Vec<Ty>,
        rows: &'a [cpl_ir::ir::GlobalRow],
    ) -> Self {
        let mut index = BTreeMap::new();
        for (i, f) in funcs.iter().enumerate() {
            index.entry(f.key.clone()).or_insert(i);
        }
        let main = (funcs.iter().position(|f| f.key == FuncKey::Main)).unwrap_or(usize::MAX);
        Bodies {
            d,
            log,
            funcs,
            index,
            globals,
            rows,
            main,
            copy: Default::default(),
            lends: Default::default(),
            fed: Default::default(),
            set_lends: Default::default(),
        }
    }
    /// The types of the fn values the bodies put in global `g`'s `k`-th set: each closure
    /// injected and each set widened into it.
    pub(crate) fn fed(&self, g: usize, k: usize) -> Vec<Ty> {
        let mut fed = self.fed.borrow_mut();
        let fed = fed.get_or_insert_with(|| {
            let mut out: BTreeMap<(usize, usize), Vec<Ty>> = BTreeMap::new();
            for f in &self.funcs {
                cpl_ir::ir::visit_exprs(f, &mut |e| {
                    if let (EK::Inject(x) | EK::Widen(x), Ty::Fn(_, _, SetTy::Global(g, k))) =
                        (&e.kind, &e.ty)
                    {
                        out.entry((*g, *k)).or_default().push(x.ty.clone());
                    }
                });
            }
            out
        });
        fed.get(&(g, k)).cloned().unwrap_or_default()
    }
    /// Global `g`'s binding facts.
    /// Whether a value of type `t` can hold a fn value.
    pub(crate) fn has_fn(&self, t: &Ty, depth: usize) -> bool {
        if depth > 8 {
            return false;
        }
        if let Ty::Fn(..) | Ty::Clo(_) = t {
            return true;
        }
        if let Ty::Struct(s, args, _) = t {
            return args.iter().any(|a| self.has_fn(a, depth + 1))
                || (self.d.fields(*s).iter()).any(|(_, f)| self.has_fn(f, depth + 1));
        }
        if let Ty::Raw(x) | Ty::Lent(x) | Ty::Ref(x) | Ty::Mut(x) | Ty::Lends(x) = t {
            return self.has_fn(x, depth + 1);
        }
        false
    }
    pub(crate) fn row(&self, g: usize) -> Option<&cpl_ir::ir::GlobalRow> {
        self.rows.get(g)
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
            Ty::Mut(t) | Ty::Lends(t) => self.holds(t, depth),
            Ty::Struct(..) => most(self.parts(t)),
            Ty::Clo(c) => match (self.closure(t), &**c) {
                (Some(i), _) => match (most(self.captures(i)), self.funcs[i].moving) {
                    (Holds::Storage, false) => Holds::Address,
                    (h, _) => h,
                },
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
        (self.d.param_tys(r.decl).get(k)).is_some_and(|t| {
            let mut ps = BTreeSet::new();
            cpl_ty::ty::params_in(t, &mut ps);
            !ps.is_empty() && self.lends_nothing(&s.ty(t), 0)
        })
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
        let mut copy = f.map(|f| self.d.copy_params(f)).unwrap_or_default();
        // A local typed `[V]T` makes `V` a domain, as the checker requires (R04.3).
        if let Some(g) = self.funcs.get(i) {
            g.locals
                .iter()
                .for_each(|t| self.d.domains_in(t, &mut copy));
        }
        *self.copy.borrow_mut() = copy;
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
    fn declared(&self, i: usize, l: usize) -> cpl_ir::ir::Declared {
        let fields = |s| (self.d.fields(s).iter()).map(|(_, t)| t.clone()).collect();
        (self.funcs.get(i).and_then(|f| f.locals.get(l)))
            .map_or_else(Default::default, |t| cpl_ir::ir::Declared::of(t, &fields))
    }
    fn named(&self, n: &cpl_ir::whole::Named) -> Option<usize> {
        let cpl_ir::whole::Named::Top(t) = n else {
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
