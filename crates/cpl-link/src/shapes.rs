//! The linked struct and sum types met so far, each with its parts.
use crate::{Env, Linker};
use cpl_base::build::Checks;
use cpl_ir::prog::{parts, CTy};
use cpl_ty::ty::{RangeRef, Ty};
use std::collections::{BTreeMap, BTreeSet};

/// Each struct type's fields and each sum type's payloads, as linked.
#[derive(Default)]
pub(crate) struct Shapes {
    pub(crate) structs: BTreeMap<CTy, Vec<CTy>>,
    pub(crate) sums: BTreeMap<CTy, Vec<CTy>>,
    /// The types whose parts are taken all the way down (`Linker::shape_all`).
    whole: BTreeSet<CTy>,
}

impl Shapes {
    pub(crate) fn parts(&self, t: &CTy) -> Vec<CTy> {
        parts(&self.structs, &self.sums, t)
    }
    /// Whether a value of type `t` holds a fn value, in itself or in any part.
    pub(crate) fn holds_fn(&self, t: &CTy, seen: &mut BTreeSet<CTy>) -> bool {
        match t {
            CTy::Fn(..) => true,
            CTy::Ref(e) | CTy::Lent(e) => self.holds_fn(e, seen),
            _ => seen.insert(t.clone()) && self.parts(t).iter().any(|p| self.holds_fn(p, seen)),
        }
    }
}

impl Linker<'_> {
    /// A packed range changes buffer storage only. A direct field, including a
    /// sum payload such as Some(D), holds an Int just like the scalar returned
    /// by the Int trait implementation. Preserve the width inside containers.
    pub(super) fn scalar_param(&self, id: cpl_ty::ty::StructId, index: usize) -> bool {
        let mut nested = BTreeSet::new();
        for field in std::iter::once(id)
            .chain(self.v.decls.payloads(id))
            .flat_map(self.v.structs)
        {
            if !matches!(field, Ty::Param(_)) {
                cpl_ty::ty::params_in(&field, &mut nested);
            }
        }
        !nested.contains(&index)
    }

    /// A type argument as written: a constant range keeps its ends, so its instance is its own.
    pub(crate) fn targ(&mut self, t: &Ty, env: &Env) -> CTy {
        match t {
            Ty::Range(lo, hi) => CTy::Range(*lo, *hi),
            Ty::RangeOf(RangeRef::Body(id)) => id.cell.map_or(CTy::Int, CTy::Packed),
            Ty::RangeTo(d, m, lo, k) => CTy::RangeTo(Box::new(self.targ(d, env)), *m, *lo, *k),
            Ty::Param(i) => env.targs.get(*i).cloned().unwrap_or(CTy::Error),
            Ty::Walked(e, w) => self.field_targ(e, self.walk_at(*w), env),
            t => self.ty(t, env),
        }
    }
    /// Takes the fields and payloads of struct type `t`, or of the one it points at or a fn
    /// type names, whichever linker typed it first: a key's type arguments arrive made, and
    /// its instance still reads their fields.
    pub(crate) fn shape(&mut self, t: &CTy, checks: Checks) {
        match t {
            CTy::Raw(e) | CTy::Ref(e) | CTy::Lent(e) | CTy::RangeTo(e, ..) => self.shape(e, checks),
            CTy::Fn(ps, r, _) => {
                ps.iter().for_each(|p| self.shape(p, checks));
                self.shape(r, checks);
            }
            CTy::Struct(d, ts, ss) => {
                if self.cache.shapes.structs.contains_key(t) {
                    return;
                }
                self.cache.shapes.structs.insert(t.clone(), Vec::new());
                let inner = Env {
                    checks,
                    targs: ts,
                    sets: ss,
                    own: None,
                };
                let fields = (self.v.structs)(*d);
                let fs = if ts.fields().is_empty() {
                    fields.iter().map(|f| self.ty(f, &inner)).collect()
                } else {
                    ts.fields().to_vec()
                };
                self.cache.shapes.structs.insert(t.clone(), fs);
                let own: Vec<Ty> = (0..ts.len()).map(Ty::Param).collect();
                let payloads: Vec<CTy> = (self.v.decls.payloads(*d).iter())
                    .map(|p| self.ty(&Ty::Struct(*p, own.clone(), Vec::new()), &inner))
                    .collect();
                if !payloads.is_empty() {
                    self.cache.shapes.sums.insert(t.clone(), payloads);
                }
            }
            CTy::Int
            | CTy::Bool
            | CTy::Char
            | CTy::U64
            | CTy::I128
            | CTy::F64
            | CTy::Unit
            | CTy::Clo(_)
            | CTy::Dom(_)
            | CTy::Packed(_)
            | CTy::Range(..)
            | CTy::Const(_)
            | CTy::Error => {}
        }
    }
    /// Takes the shape of `t` and of every type a value of it holds, as a job's program lays
    /// each out.
    pub(crate) fn shape_all(&mut self, t: &CTy, checks: Checks) {
        if !self.cache.shapes.whole.insert(t.clone()) {
            return;
        }
        self.shape(t, checks);
        let held = match t {
            CTy::Raw(e) | CTy::Ref(e) | CTy::Lent(e) | CTy::RangeTo(e, ..) => vec![(**e).clone()],
            CTy::Fn(ps, r, _) => ps.iter().chain([&**r]).cloned().collect(),
            CTy::Struct(..) => self.cache.shapes.parts(t),
            CTy::Int
            | CTy::Bool
            | CTy::Char
            | CTy::U64
            | CTy::I128
            | CTy::F64
            | CTy::Unit
            | CTy::Clo(_)
            | CTy::Dom(_)
            | CTy::Packed(_)
            | CTy::Range(..)
            | CTy::Const(_)
            | CTy::Error => vec![],
        };
        held.iter().for_each(|h| self.shape_all(h, checks));
    }
}

/// Fields and payloads of a single linked struct, including any substitutions in its key.
pub fn shape_parts(v: crate::Inputs, t: &CTy) -> Vec<CTy> {
    let mut l = Linker::new(v);
    l.take_doms([t]);
    l.shape(t, v.checks);
    l.cache.shapes.parts(t)
}

/// Ranges may share storage exactly when their cell layouts agree.
pub(super) fn cell_type(t: CTy) -> CTy {
    match t {
        CTy::Range(lo, hi) => cpl_ty::ty::IntCell::for_bounds(lo, hi).map_or(CTy::Int, CTy::Packed),
        CTy::RangeTo(..) => CTy::Int,
        other => other,
    }
}
