//! The searches the marks on fns serve, indexed fn by fn as a layer declares them.

use super::{Decls, FnDecl, FnFacts, Owner};
use crate::ty::*;
use cpl_syntax::grammar::Decorator;
use std::collections::{BTreeMap, BTreeSet};

/// The searches the `@index`, `@coerce` and `@from_op` marks serve, each keyed by the type or
/// struct it is for, not by the mark alone (decisions.md 686): each fn added in row order.
#[derive(Default, Clone, PartialEq, Debug)]
pub struct MarkIndex {
    /// Per struct, the `@index` fns whose `self` is that struct or no struct, in declaration order.
    pub index_on: BTreeMap<StructId, Vec<FnId>>,
    /// The `@index` fns whose `self` is no struct, in declaration order.
    pub index_any: Vec<FnId>,
    /// By parameter count, the struct the first `@index` fn on any `self` takes first.
    pub index_keys: BTreeMap<usize, StructId>,
    /// The structs an `@index` fn cuts from a source of another type.
    pub index_views: BTreeSet<StructId>,
    /// The first `@coerce` fn from each struct to another, and (`true`) the first lending one:
    /// what a read-only slot takes; to `None`, a scalar or a type parameter, what the struct
    /// reads as at a member or an operator it lacks (decision 750).
    pub coercions: BTreeMap<(StructId, Option<StructId>, bool), FnId>,
    /// The first `@view` fn from each struct: what a lent value of it reads as (R07.4.17).
    pub views: BTreeMap<StructId, FnId>,
    /// Per struct, its `@from_op` fns in declaration order.
    pub from_op: BTreeMap<StructId, Vec<FnId>>,
    /// The first `@pattern` fn whose result is each struct.
    pub pattern_of: BTreeMap<StructId, FnId>,
    /// Each fn with its marks, by their place in [`MARKS`].
    pub marked: BTreeSet<(usize, FnId)>,
}

/// The marks a fn's searches serve, `@input` last.
const MARKS: [Decorator; 6] = [
    Decorator::Index,
    Decorator::Coerce,
    Decorator::View,
    Decorator::FromOp,
    Decorator::Pattern,
    Decorator::Input,
];

cpl_persist::persist!(MarkIndex {
    index_on,
    index_any,
    index_keys,
    index_views,
    coercions,
    views,
    from_op,
    pattern_of,
    marked,
});

fn head(t: Option<&Ty>) -> Option<StructId> {
    if let Some(Ty::Struct(s, ..)) = t {
        Some(*s)
    } else {
        None
    }
}

impl MarkIndex {
    /// `d`'s fns' marks, each mark's fns in the order `d` lists them.
    pub(crate) fn of(d: &Decls) -> MarkIndex {
        let mut m = MarkIndex::default();
        let lists = [
            &d.index_fns,
            &d.coercions,
            &d.view_fns,
            &d.from_op,
            &d.pattern_fns,
            &d.input_fns,
        ];
        for (i, fns) in lists.into_iter().enumerate() {
            for &f in fns {
                m.mark(f, &d.fns[f], i);
            }
        }
        m
    }

    /// Fn `f`'s marks, after every fn of a row before it. A fn already added adds nothing: a
    /// scope adds its own fns to std's, and the core is both.
    pub fn add(&mut self, f: FnId, fd: &FnDecl, x: &FnFacts) {
        if (0..MARKS.len()).any(|i| self.marked.contains(&(i, f))) {
            return;
        }
        let on = [x.index, x.coercion, x.view, x.from_op, x.pattern, x.input];
        for (i, on) in on.into_iter().enumerate() {
            if on {
                self.mark(f, fd, i);
            }
        }
    }

    /// Whether fn `f` carries mark `d`.
    pub fn marked(&self, f: FnId, d: Decorator) -> bool {
        (MARKS.iter().position(|m| *m == d)).is_some_and(|i| self.marked.contains(&(i, f)))
    }

    /// The `@coerce` fn from `from` to `to`, or the lending one; a pair with only a lending fn
    /// converts by it everywhere.
    pub fn coercion(&self, from: StructId, to: Option<StructId>, lent: bool) -> Option<FnId> {
        let got = |lent| self.coercions.get(&(from, to, lent)).copied();
        got(lent).or_else(|| got(true))
    }

    /// The `@index` fns a value of type `on` indexes through.
    pub fn index_fns(&self, on: &Ty) -> &[FnId] {
        let own = if let Ty::Struct(s, ..) = on {
            self.index_on.get(s)
        } else {
            None
        };
        own.map_or(self.index_any.as_slice(), Vec::as_slice)
    }

    /// Fn `f`'s mark `MARKS[i]` into its search.
    fn mark(&mut self, f: FnId, fd: &FnDecl, i: usize) {
        self.marked.insert((i, f));
        let search: [fn(&mut Self, FnId, &FnDecl); MARKS.len()] = [
            Self::index,
            Self::coerce,
            Self::view,
            Self::add_from_op,
            Self::pattern,
            |_, _, _| {},
        ];
        search[i](self, f, fd);
    }

    fn view(&mut self, f: FnId, fd: &FnDecl) {
        if let Some(h) = head(fd.params.first().map(|p| &p.ty)) {
            self.views.entry(h).or_insert(f);
        }
    }

    fn add_from_op(&mut self, f: FnId, fd: &FnDecl) {
        if let Some(Owner::Struct(s)) = fd.owner {
            self.from_op.entry(s).or_default().push(f);
        }
    }

    fn pattern(&mut self, f: FnId, fd: &FnDecl) {
        if let Some(s) = head(Some(&fd.ret)) {
            self.pattern_of.entry(s).or_insert(f);
        }
    }

    fn index(&mut self, f: FnId, fd: &FnDecl) {
        let own = head(fd.self_ty.as_ref());
        let ret = head(Some(&fd.ret));
        if ret.is_some() && ret != own {
            self.index_views.extend(ret);
        }
        match own {
            Some(s) => {
                let any = &self.index_any;
                (self.index_on.entry(s).or_insert_with(|| any.clone())).push(f);
            }
            None => {
                self.index_on.values_mut().for_each(|on| on.push(f));
                self.index_any.push(f);
                if let (Some(Ty::Param(_)), Some(k)) =
                    (&fd.self_ty, head(fd.params.first().map(|p| &p.ty)))
                {
                    self.index_keys.entry(fd.params.len()).or_insert(k);
                }
            }
        }
    }

    fn coerce(&mut self, f: FnId, fd: &FnDecl) {
        let first = head(fd.params.first().map(|p| &p.ty));
        if let (Some(h), Some(w)) = (first, head(Some(&fd.ret))) {
            let lends = fd.lends.is_some() && !fd.params[0].owned;
            if h != w {
                self.coercions.entry((h, Some(w), lends)).or_insert(f);
            }
        } else if let (Some(h), true) = (
            first,
            matches!(
                fd.ret,
                Ty::Param(_) | Ty::Int | Ty::Bool | Ty::Char | Ty::U64 | Ty::I128 | Ty::F64
            ) || fd.ret.is_int_range(),
        ) {
            self.coercions.entry((h, None, false)).or_insert(f);
        }
    }
}

impl cpl_base::show::Show for MarkIndex {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("marked", self.marked.len());
        out.count("coercions", self.coercions.len());
    }
}
