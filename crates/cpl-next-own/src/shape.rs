//! The type questions own's walk asks of the bodies it walks, so one walk runs over link's
//! instances and, per item, over a scope's generic bodies.

use cpl_next_ir::ir::{Expr, Func, IrStage, Target};
use cpl_next_ir::prog::{CTy, Program};
use cpl_next_ty::ty::StructId;

/// What the walk needs to know of a type's shape.
pub(crate) enum Kind<'t, T> {
    /// A number, a `Bool`, a `Char`, `()` or a domain position: it holds nothing.
    Scalar,
    /// A view or a reference: it holds what it was cut from.
    View,
    /// A fn value: it holds its captures.
    FnValue,
    Struct(StructId),
    Raw(&'t T),
    Other,
}

/// A type of the IR the walk reads: link's or a generic body's.
pub(crate) trait Stage: IrStage + Clone + Eq + std::hash::Hash + std::fmt::Debug {}
impl<T: IrStage + Clone + Eq + std::hash::Hash + std::fmt::Debug> Stage for T {}

/// The bodies one walk visits, by index, and what their types hold.
pub(crate) trait Shape<T: Stage> {
    fn get(&self, i: usize) -> Option<&Func<T>>;
    fn len(&self) -> usize;
    /// The body the program's top level runs in.
    fn main(&self) -> usize;
    fn global(&self, g: usize) -> Option<&T>;
    fn plain(&self, t: &T) -> bool;
    fn copied(&self, t: &T) -> bool;
    fn stores(&self, t: &T) -> bool;
    fn parts(&self, t: &T) -> Vec<T>;
    fn kind<'t>(&self, t: &'t T) -> Kind<'t, T>;
    /// A fn value each of whose members captures nothing.
    fn captures_nothing(&self, t: &T) -> bool;
    /// The body a call names, when it names one.
    fn direct(&self, t: &Target<T>) -> Option<usize>;
    /// The bodies a call can run: its target, or each closure of a fn value's set.
    fn callees(&self, t: &Target<T>, f: Option<&Expr<T>>) -> Vec<usize>;
    /// The body of the closure a value of `t` is.
    fn closure(&self, t: &T) -> Option<usize>;
    /// What local `l` of body `i` is declared as in its generic fn.
    fn declared(&self, i: usize, l: usize) -> cpl_next_ir::ir::Declared;
    /// Whether a call to `t` keeps nothing of its `k`-th argument whatever its body keeps:
    /// that parameter's type names a type parameter and is plain at the call (R05.5.3, 758).
    fn plain_keep(&self, _: &Target<T>, _: usize) -> bool {
        false
    }
    /// Whether what a generator call to `t` yields lends nothing at that call: its item type,
    /// with the call's type arguments, is plain, so the walk holds none of its arguments.
    fn plain_items(&self, t: &Target<T>) -> bool {
        let f = self.direct(t).and_then(|i| self.get(i));
        f.and_then(|f| f.region.as_ref())
            .is_some_and(|(lend, t)| !lend && self.plain(t))
    }
    /// The walk enters body `i`: a generic body's types mean its own parameters there.
    fn enter(&self, _: usize) {}
    /// The global a place names before link numbers it.
    fn named(&self, _: &T::Named) -> Option<usize> {
        None
    }
    /// How many domain sizes link hands body `i` ahead of its declared arguments.
    fn hidden(&self, _: usize) -> usize {
        0
    }
}

impl Shape<CTy> for Program {
    fn get(&self, i: usize) -> Option<&Func<CTy>> {
        self.insts.get(i)
    }
    fn len(&self) -> usize {
        self.insts.len()
    }
    fn main(&self) -> usize {
        self.main
    }
    fn hidden(&self, i: usize) -> usize {
        self.hidden.get(i).map_or(0, Vec::len)
    }
    fn global(&self, g: usize) -> Option<&CTy> {
        self.globals.get(g)
    }
    fn plain(&self, t: &CTy) -> bool {
        Program::plain(self, t)
    }
    fn copied(&self, t: &CTy) -> bool {
        Program::copied(self, t)
    }
    fn stores(&self, t: &CTy) -> bool {
        Program::stores(self, t)
    }
    fn parts(&self, t: &CTy) -> Vec<CTy> {
        Program::parts(self, t)
    }
    fn kind<'t>(&self, t: &'t CTy) -> Kind<'t, CTy> {
        match t {
            CTy::Int
            | CTy::Bool
            | CTy::Char
            | CTy::U64
            | CTy::I128
            | CTy::F64
            | CTy::Unit
            | CTy::Dom(_) => Kind::Scalar,
            CTy::Lent(_) | CTy::Ref(_) => Kind::View,
            CTy::Fn(..) | CTy::Clo(_) => Kind::FnValue,
            CTy::Struct(s, ..) => Kind::Struct(*s),
            CTy::Raw(t) => Kind::Raw(t),
            _ => Kind::Other,
        }
    }
    fn captures_nothing(&self, t: &CTy) -> bool {
        match t {
            CTy::Clo(k) => self.captures(k).is_empty(),
            CTy::Fn(_, _, ms) => ms.iter().all(|k| self.captures(k).is_empty()),
            _ => false,
        }
    }
    fn direct(&self, t: &Target<CTy>) -> Option<usize> {
        match t {
            Target::Inst(i) => Some(*i),
            _ => None,
        }
    }
    fn callees(&self, t: &Target<CTy>, f: Option<&Expr<CTy>>) -> Vec<usize> {
        let mut cs = match (t, f.map(|e| &e.ty)) {
            (Target::Inst(i), _) => vec![*i],
            (_, Some(CTy::Fn(_, _, s))) => s
                .iter()
                .filter_map(|k| self.index.get(k).copied())
                .collect(),
            (_, Some(t @ CTy::Clo(_))) => self.closure(t).into_iter().collect(),
            _ => vec![],
        };
        // After a link error, an instance may be named but never built: there is nothing to walk.
        cs.retain(|i| *i < self.insts.len());
        cs
    }
    fn declared(&self, i: usize, l: usize) -> cpl_next_ir::ir::Declared {
        (self.insts.get(i).and_then(|f| f.declared.get(l)).cloned()).unwrap_or_default()
    }
    fn closure(&self, t: &CTy) -> Option<usize> {
        let CTy::Clo(k) = t else { return None };
        self.index.get(k).copied()
    }
}
