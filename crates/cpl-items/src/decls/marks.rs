//! The searches the marks on fns serve, indexed once a layer declares its fns.

use super::{Decls, Owner};
use crate::ty::*;
use std::collections::{BTreeMap, BTreeSet};

/// The searches the `@index`, `@coerce` and `@from_op` marks serve, each keyed by the type or
/// struct it is for, not by the mark alone (decisions.md 686): built once a layer declares its fns.
#[derive(Default, Clone, PartialEq)]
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
    /// The fns filling the trace role.
    pub trace: BTreeSet<FnId>,
    /// The first `@pattern` fn whose result is each struct.
    pub pattern_of: BTreeMap<StructId, FnId>,
}

impl MarkIndex {
    pub(crate) fn of(d: &Decls) -> MarkIndex {
        let head = |t: Option<&Ty>| {
            if let Some(Ty::Struct(s, ..)) = t {
                Some(*s)
            } else {
                None
            }
        };
        let mut m = MarkIndex::default();
        let own = |f: &FnId| head(d.fns[f].self_ty.as_ref());
        for &f in &d.index_fns {
            let fd = &d.fns[f];
            let ret = head(Some(&fd.ret));
            if ret.is_some() && ret != own(&f) {
                m.index_views.extend(ret);
            }
            match own(&f) {
                Some(s) => {
                    let on: Vec<FnId> = (d.index_fns.iter().copied())
                        .filter(|g| own(g).is_none_or(|x| x == s))
                        .collect();
                    m.index_on.insert(s, on);
                }
                None => {
                    m.index_any.push(f);
                    if let (Some(Ty::Param(_)), Some(k)) =
                        (&fd.self_ty, head(fd.params.first().map(|p| &p.ty)))
                    {
                        m.index_keys.entry(fd.params.len()).or_insert(k);
                    }
                }
            }
        }
        for &f in &d.coercions {
            let fd = &d.fns[f];
            if let (Some(h), Some(w)) =
                (head(fd.params.first().map(|p| &p.ty)), head(Some(&fd.ret)))
            {
                let lends = fd.lends.is_some() && !fd.params[0].owned;
                if h != w {
                    m.coercions.entry((h, Some(w), lends)).or_insert(f);
                }
            } else if let (Some(h), true) = (
                head(fd.params.first().map(|p| &p.ty)),
                matches!(
                    fd.ret,
                    Ty::Param(_) | Ty::Int | Ty::Bool | Ty::Char | Ty::U64 | Ty::I128 | Ty::F64
                ) || fd.ret.is_int_range(),
            ) {
                m.coercions.entry((h, None, false)).or_insert(f);
            }
        }
        // A pair with only a lending fn converts by it everywhere.
        let lent: Vec<_> = (m.coercions.iter())
            .filter(|(k, _)| k.2)
            .map(|(k, f)| (*k, *f))
            .collect();
        for ((h, w, _), f) in lent {
            m.coercions.entry((h, w, false)).or_insert(f);
        }
        for &f in &d.view_fns {
            let fd = &d.fns[f];
            if let Some(h) = head(fd.params.first().map(|p| &p.ty)) {
                m.views.entry(h).or_insert(f);
            }
        }
        for &f in &d.from_op {
            if let Some(Owner::Struct(s)) = d.fns[f].owner {
                m.from_op.entry(s).or_default().push(f);
            }
        }
        m.trace = d.roles.trace.iter().copied().collect();
        for &f in &d.pattern_fns {
            if let Some(s) = head(Some(&d.fns[f].ret)) {
                m.pattern_of.entry(s).or_insert(f);
            }
        }
        m
    }
}
