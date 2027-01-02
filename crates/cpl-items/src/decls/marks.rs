//! The searches the marks on fns serve, indexed fn by fn as a layer declares them.

use super::{Decls, FnDecl, FnFacts, ModId, Owner};
use crate::ty::*;
use cpl_base::show::{Names, Show, Shown};
use cpl_syntax::grammar::Decorator;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Only these attributes contribute to searches across functions.
#[derive(Clone, Copy)]
enum Kind {
    Index,
    Coerce,
    View,
    FromOp,
    Pattern,
}

const MARKS: [(Decorator, Kind); 5] = [
    (Decorator::Index, Kind::Index),
    (Decorator::Coerce, Kind::Coerce),
    (Decorator::View, Kind::View),
    (Decorator::FromOp, Kind::FromOp),
    (Decorator::Pattern, Kind::Pattern),
];

impl FnFacts {
    /// Membership is a fact about one function, even for attributes
    /// like `@input` that have no cross-function searches.
    pub fn marked(&self, decorator: Decorator) -> bool {
        [
            (Decorator::Input, self.input),
            (Decorator::Index, self.index),
            (Decorator::Coerce, self.coercion),
            (Decorator::View, self.view),
            (Decorator::FromOp, self.from_op),
            (Decorator::Pattern, self.pattern),
        ]
        .into_iter()
        .any(|(d, present)| present && d == decorator)
    }
}

/// One search an attribute contributes to. A generic index function
/// contributes to every receiver bucket, in declaration order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum MarkKey {
    Index(Option<StructId>),
    IndexKey(usize),
    IndexView(StructId),
    Coercion(StructId, Option<StructId>, bool),
    View(StructId),
    FromOp(StructId),
    Pattern(StructId),
}

cpl_persist::persist!(
    enum MarkKey {
        Index(on),
        IndexKey(n),
        IndexView(s),
        Coercion(from, to, lent),
        View(s),
        FromOp(s),
        Pattern(s),
    }
);

impl Show for MarkKey {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        use cpl_base::log::Val;
        let kind = match self {
            Self::Index(on) => {
                on.show(names, out);
                "index"
            }
            Self::IndexKey(n) => {
                out.count("params", *n);
                "index_key"
            }
            Self::IndexView(s) => {
                s.show(names, out);
                "index_view"
            }
            Self::Coercion(from, to, lent) => {
                (from, to, lent).show(names, out);
                "coercion"
            }
            Self::View(s) => {
                s.show(names, out);
                "view"
            }
            Self::FromOp(s) => {
                s.show(names, out);
                "from_op"
            }
            Self::Pattern(s) => {
                s.show(names, out);
                "pattern"
            }
        };
        out.field("mark_kind", Val::Text(kind.into()));
    }
}

/// A function can supply several searches. Only the index-key search
/// returns a struct instead of the function itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub home: ModId,
    pub f: FnId,
    pub key: MarkKey,
    pub index_key: Option<StructId>,
}

impl Show for Mark {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        self.key.show(names, out);
        self.f.show(names, out);
    }
}

impl Mark {
    pub fn publish(f: FnId, fd: &FnDecl, x: &FnFacts, out: &mut Vec<Self>) {
        for (decorator, kind) in MARKS {
            if x.marked(decorator) {
                Self::emit(f, fd, kind, |m| out.push(m));
            }
        }
    }

    fn emit(f: FnId, fd: &FnDecl, kind: Kind, mut emit: impl FnMut(Self)) {
        let mark = |key| Self {
            home: fd.module,
            f,
            key,
            index_key: None,
        };
        let first = head(fd.params.first().map(|p| &p.ty));
        let ret = head(Some(&fd.ret));
        let key = match kind {
            Kind::Index => {
                let own = head(fd.self_ty.as_ref());
                if let Some(s) = ret.filter(|_| ret != own) {
                    emit(mark(MarkKey::IndexView(s)));
                }
                if matches!(fd.self_ty, Some(Ty::Param(_))) && first.is_some() {
                    emit(Self {
                        index_key: first,
                        ..mark(MarkKey::IndexKey(fd.params.len()))
                    });
                }
                MarkKey::Index(own)
            }
            Kind::Coerce => {
                let Some(from) = first else { return };
                if let Some(to) = ret {
                    if from == to {
                        return;
                    }
                    let lent = fd.lends.is_some() && !fd.params[0].owned;
                    MarkKey::Coercion(from, Some(to), lent)
                } else if matches!(
                    fd.ret,
                    Ty::Param(_) | Ty::Int | Ty::Bool | Ty::Char | Ty::U64 | Ty::I128 | Ty::F64
                ) || fd.ret.is_int_range()
                {
                    MarkKey::Coercion(from, None, false)
                } else {
                    return;
                }
            }
            Kind::View => {
                let Some(s) = first else { return };
                MarkKey::View(s)
            }
            Kind::FromOp => {
                let Some(Owner::Struct(s)) = fd.owner else {
                    return;
                };
                MarkKey::FromOp(s)
            }
            Kind::Pattern => {
                let Some(s) = ret else { return };
                MarkKey::Pattern(s)
            }
        };
        emit(mark(key));
    }
}

fn head(t: Option<&Ty>) -> Option<StructId> {
    if let Some(Ty::Struct(s, ..)) = t {
        Some(*s)
    } else {
        None
    }
}

/// One layer's candidates, in row order within each search. Dense
/// module positions belong to this layer's manifest.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct MarkBuckets {
    by_key: BTreeMap<MarkKey, Vec<Candidate>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Candidate {
    pub home: ModId,
    pub f: FnId,
    pub index_key: Option<StructId>,
}

cpl_persist::persist!(MarkBuckets { by_key });
cpl_persist::persist!(Candidate { home, f, index_key });

impl Show for MarkBuckets {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.count("keys", self.by_key.len());
    }
}

impl Show for Candidate {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        self.f.show(names, out);
        self.index_key.show(names, out);
    }
}

impl MarkBuckets {
    /// The remaining unkeyed checks read the collector's lists directly.
    pub(crate) fn of(d: &Decls) -> Self {
        let mut buckets = Self::default();
        for (decorator, kind) in MARKS {
            for &f in crate::views::Marks::marked_fns(d, decorator) {
                Mark::emit(f, &d.fns[f], kind, |m| buckets.add(m));
            }
        }
        buckets
    }

    pub fn add(&mut self, mark: Mark) {
        let row = Candidate {
            home: mark.home,
            f: mark.f,
            index_key: mark.index_key,
        };
        // A generic index applies before, between and after specific
        // overloads. Start each new receiver with the preceding generics.
        if let MarkKey::Index(receiver) = mark.key {
            if receiver.is_none() {
                for (key, bucket) in &mut self.by_key {
                    if matches!(key, MarkKey::Index(Some(_))) {
                        bucket.push(row);
                    }
                }
            } else if !self.by_key.contains_key(&mark.key) {
                let any = self.get(MarkKey::Index(None)).to_vec();
                self.by_key.insert(mark.key, any);
            }
        }
        self.by_key.entry(mark.key).or_default().push(row);
    }

    pub fn keys(&self) -> impl Iterator<Item = MarkKey> + '_ {
        self.by_key.keys().copied()
    }

    pub fn get(&self, key: MarkKey) -> &[Candidate] {
        if let Some(rows) = self.by_key.get(&key) {
            return rows;
        }
        if let MarkKey::Index(Some(_)) = key {
            return self.get(MarkKey::Index(None));
        }
        &[]
    }
}

/// Only the observable part of a lookup reaches a checker. Module
/// positions and the ranks used to combine them never invalidate a body.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct MarkMatches {
    pub fns: Arc<[FnId]>,
    pub index_key: Option<StructId>,
}

impl MarkMatches {
    pub fn extend(&mut self, rows: &[Candidate]) {
        let Some(first) = rows.first() else { return };
        self.index_key = self.index_key.or(first.index_key);
        self.fns = self
            .fns
            .iter()
            .copied()
            .chain(rows.iter().map(|h| h.f))
            .collect();
    }
}

impl Show for MarkMatches {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        self.fns.show(names, out);
        self.index_key.show(names, out);
    }
}
