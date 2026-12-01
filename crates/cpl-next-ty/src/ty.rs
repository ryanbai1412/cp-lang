//! Contract "facts/types": one type representation for every layer.
//! Var forms exist only inside the checker; `zonk` removes them.

/// A fn declaration: an index into `Decls::fns`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct FnId(pub crate::ids::ItemNo);
/// A value the program's top level binds under one name, numbered by its item (`ItemNo`), so
/// not by its place in `Decls::top_values`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct TopValueId(pub crate::ids::ItemNo);
/// A struct declaration: an index into `Decls::structs`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct StructId(pub crate::ids::ItemNo);
/// An impl, written or derived, keyed by the item it is written at and its place among that
/// item's impls.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct ImplId(pub crate::ids::ItemNo);
/// An impl's place in one lookup: decls' impl `i`, or row `i` of the layer checking a body. It
/// keys one answer, never a stored table.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ImplIdx {
    Decl(ImplId),
    Row(usize),
}
/// A trait declaration: an index into `Decls::traits`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct TraitId(pub crate::ids::ItemNo);
pub type LocalId = usize;
/// The body what a check makes sits in: the top level, a fn, or a library const's initializer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum BodyOf {
    Top,
    Fn(FnId),
    Const(crate::ids::ItemNo),
}

/// A lambda is named by the body it sits in, the context copy of that body, and which of its
/// lambdas it is: what checks it, not the order bodies are checked. Printed
/// `LambdaId(owner:copy:n)`, the owner blank at the top level and `c` and its number for a
/// const, and read back by [`str::parse`] from the part inside the parentheses.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LambdaId {
    pub owner: BodyOf,
    pub copy: u64,
    pub n: u32,
}

impl std::fmt::Debug for LambdaId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let owner = match self.owner {
            BodyOf::Top => String::new(),
            BodyOf::Fn(o) => o.0 .0.to_string(),
            BodyOf::Const(c) => format!("c{}", c.0),
        };
        write!(f, "LambdaId({owner}:{}:{})", self.copy, self.n)
    }
}

impl std::str::FromStr for LambdaId {
    type Err = ();
    /// `owner:copy:n` as [`LambdaId`]'s `Debug` prints it inside the parentheses.
    fn from_str(s: &str) -> Result<Self, ()> {
        let mut parts = s.split(':');
        let mut next = || parts.next().ok_or(());
        let owner = match next()? {
            "" => BodyOf::Top,
            o => match o.strip_prefix('c') {
                Some(c) => BodyOf::Const(crate::ids::ItemNo(c.parse().map_err(|_| ())?)),
                None => BodyOf::Fn(FnId(crate::ids::ItemNo(o.parse().map_err(|_| ())?))),
            },
        };
        let copy = next()?.parse().map_err(|_| ())?;
        let n = next()?.parse().map_err(|_| ())?;
        match parts.next() {
            None => Ok(LambdaId { owner, copy, n }),
            Some(_) => Err(()),
        }
    }
}

/// A call passing sets, named as a lambda is: by the fn it sits in, the context copy, and
/// which of that body's set-passing calls it is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct AddedId {
    pub owner: BodyOf,
    pub copy: u64,
    pub n: u32,
}

/// A domain's identity: the item that declares it, the body of that item's that declares it
/// (`None` for its signatures), and its place among those. Declaring a domain elsewhere
/// renames none, so an item's answers keep their domains across edits.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DomId {
    pub item: crate::ids::ItemId,
    pub body: Option<DomBody>,
    pub nth: u32,
}

/// `program.V#0`, or `program.f@0.0#1` for a body's: what a message names a domain by.
impl std::fmt::Display for DomId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let item = &self.item;
        write!(f, "{}", item.module)?;
        if !item.name.is_empty() {
            write!(f, ".{}", item.name)?;
        }
        if let Some(b) = self.body {
            write!(f, "@{}.{}", b.fn_at, b.copy)?;
        }
        write!(f, "#{}", self.nth)
    }
}

impl std::fmt::Debug for DomId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(self, f)
    }
}

/// The body a domain is declared in: its fn's place among its item's fns (`u32::MAX` for the
/// item's own statements), and which context copy of it is checked (R09.1.3).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct DomBody {
    pub fn_at: u32,
    pub copy: u64,
}

/// Which [`Ty::RangeOf`] a range is: one a signature writes with ends that read top-level
/// `let`s, by where it is written (R02.10.3), or one a body writes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RangeRef {
    Top(crate::ids::SourceId),
    Body(BodyRange),
}

/// A range a body writes, named as a lambda is: by the fn it sits in (`None` for the top
/// level), the context copy, and which of that body's ranges it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BodyRange {
    pub owner: BodyOf,
    pub copy: u64,
    pub n: u32,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Ty {
    Int,
    /// `lo..=hi` with constant ends: an `Int` that a slot of this type is promised to hold. A
    /// value read from the slot is an `Int`; an `Int` stored into it is checked (R03.1.4).
    Range(i64, i64),
    /// A range written in a body with an end that is a run-time value: `1..=n`. Each one written
    /// is a type of its own; its ends are values held where it is written (`check::RangeInfo`).
    RangeOf(RangeRef),
    /// `_..=_` as an impl's type: every range type and never `Int`. It binds the impl's
    /// parameter `i`, which its body names `Self`, to the range type it is for.
    AnyRange(usize),
    /// `lo..=D.m + k` in a declaration: a range whose end is a static getter `m` of `Domain`, of
    /// a domain type, give or take a constant (`dep: [V]0..=V.count`). A store checks it against `D.m` where
    /// it is made, so it keeps the end a struct's arguments give it (R03.1.4).
    RangeTo(Box<Ty>, FnId, i64, i64),
    /// `lo..hi` with an end that is a value parameter (`0..P` of `Mod<P>`, R03.5.1). Built only
    /// through [`Ty::range_ends`], which gives `Range` once both ends are singletons, so a fully
    /// substituted type never holds it.
    RangeEnds {
        lo: End,
        hi: End,
        inclusive: bool,
    },
    /// A constant as a value parameter's argument: `998_244_353` of `Mod<998_244_353>`, a
    /// type of its own and never a range (R08.2.4).
    Const(ConstArg),
    Bool,
    /// An ASCII character, `0..=127`, one byte.
    Char,
    /// `0..=2^64-1`, wrapping (R02.1).
    U64,
    /// A signed 128-bit integer, for products past `Int`; overflow traps (R02.1, R03.4).
    I128,
    /// An IEEE double (R02.1).
    F64,
    Unit,
    Raw(Box<Ty>),
    /// A closure's view of a `var` of the fn around it. Made by lowering only.
    Ref(Box<Ty>),
    /// A heap value a struct slot holds lent from the caller (R05.5.3) instead of owning it.
    /// Made by lowering only; a plain type in it is just that type.
    Lent(Box<Ty>),
    Struct(StructId, Vec<Ty>, Vec<SetTy>),
    /// A stored function value: one of the closures in the set.
    Fn(Vec<Ty>, Box<Ty>, SetTy),
    /// A `mut` parameter of a function type, `(mut S, T) -> ()`: the caller lends the place
    /// (R01.8.1, R05.4.1). Only ever a parameter of a `Fn` or of a closure's signature.
    Mut(Box<Ty>),
    /// A borrowed result of a function type, `A -> lends R`: a call returns a read lend of the
    /// fn value's captures and its read arguments (R05.10.18). Only ever a `Fn`'s result.
    Lends(Box<Ty>),
    /// A closure's own type: a named fn or a lambda. Zero or more captures.
    Clo(Box<CloRef>),
    Param(usize),
    /// Field `k` of a type parameter's value's type, in a copy checked at that parameter's
    /// argument (R08.2.13): a walk's field, which link reads off the argument, lent marks and
    /// all, so a lent pack field stays lent.
    Field(Box<Ty>, usize),
    /// A domain declared in a body: `domain V = 0..n`. Its size is a run-time value.
    Dom(DomId),
    Var(usize),
    Error,
}
/// An end of a [`Ty::RangeEnds`]: a constant, or a type that names one value (a parameter whose
/// argument is a singleton range, `Mod<7>`'s `7..=7`).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum End {
    Lit(i64),
    Of(Box<Ty>),
    /// A value the program's top level binds with `let`, fixed before any fn runs (R02.10.3),
    /// and the range its own type declares, which bounds what the end can be.
    Global {
        id: TopValueId,
        within: (i64, i64),
    },
}

impl End {
    fn value(&self) -> Option<i64> {
        match self {
            End::Lit(k) => Some(*k),
            End::Of(t) => t.singleton(),
            End::Global { .. } => None,
        }
    }

    /// The least and greatest value the end can be: a constant is itself, a top-level value
    /// lies in its declared range; `None` for a parameter's that is not yet known.
    pub fn bounds(&self) -> Option<(i64, i64)> {
        match self {
            End::Global { within, .. } => Some(*within),
            e => e.value().map(|k| (k, k)),
        }
    }
}

impl Ty {
    /// Whether the type is a range type of `Int`s: its value is an `Int`, checked into the
    /// range as it is stored (R03.1.4).
    pub fn is_int_range(&self) -> bool {
        matches!(
            self,
            Ty::Range(..) | Ty::RangeOf(_) | Ty::RangeTo(..) | Ty::RangeEnds { .. }
        )
    }

    /// The one value a singleton range type holds: `7` of `Mod<7>`'s argument `7..=7`.
    pub fn singleton(&self) -> Option<i64> {
        match self {
            Ty::Range(a, b) if a == b => Some(*a),
            _ => None,
        }
    }

    /// The range `lo..hi` (`..=` when `inclusive`), as `Range` when both ends are known values.
    pub fn range_ends(lo: End, hi: End, inclusive: bool) -> Ty {
        let hi_at = hi
            .value()
            .and_then(|b| if inclusive { Some(b) } else { b.checked_sub(1) });
        match (lo.value(), hi_at) {
            (Some(a), Some(b)) => Ty::Range(a, b),
            _ => Ty::RangeEnds { lo, hi, inclusive },
        }
    }

    /// The values a range type proves its value lies in, from its ends' own bounds: what a
    /// store of it needs no check for, and the width that holds it.
    pub fn proven(&self) -> Option<(i64, i64)> {
        match self {
            Ty::Range(a, b) => Some((*a, *b)),
            Ty::RangeEnds { lo, hi, inclusive } => {
                let (a, _) = lo.bounds()?;
                let (_, b) = hi.bounds()?;
                Some((a, if *inclusive { b } else { b.checked_sub(1)? }))
            }
            _ => None,
        }
    }

    /// R1 before instancing (`prog::holds` after it): what a value of this type holds, where
    /// `fields` gives a struct's field types. A fn value holds an address, as it captures heap
    /// values by reference (R05.10.1-2); a type parameter could be a heap type.
    pub fn holds(&self, fields: &dyn Fn(&Ty) -> Vec<Ty>, depth: usize) -> Holds {
        match self {
            Ty::Int
            | Ty::Range(..)
            | Ty::RangeOf(_)
            | Ty::RangeTo(..)
            | Ty::RangeEnds { .. }
            | Ty::Bool
            | Ty::Char
            | Ty::U64
            | Ty::I128
            | Ty::F64
            | Ty::Unit
            | Ty::Dom(_) => Holds::Nothing,
            Ty::Fn(..) | Ty::Clo(_) | Ty::Ref(_) | Ty::Lent(_) => Holds::Address,
            Ty::Struct(..) if depth < 8 => (fields(self).iter())
                .map(|f| f.holds(fields, depth + 1))
                .max()
                .unwrap_or(Holds::Nothing),
            _ => Holds::Storage,
        }
    }
    /// R1: using a value of this type copies it rather than moving it (`holds`).
    pub fn copied(&self, fields: &dyn Fn(&Ty) -> Vec<Ty>) -> bool {
        self.holds(fields, 0) != Holds::Storage
    }
    /// The value a slot of this type holds: a lent mark applies to slots, not values.
    pub fn unlent(&self) -> &Ty {
        match self {
            Ty::Lent(t) => t,
            t => t,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum SetTy {
    Var(usize),
    /// The i-th implicit set parameter of the enclosing fn or struct.
    Param(usize),
    /// "Whatever the fn a call reaches adds to its `slot`-th set argument": `call_adds[i]` is
    /// that call and slot (`SetAdds`), a fn's result slots after its own sets. Resolved per instance.
    AddedAt(AddedId),
    /// In a signature: the k-th function type of the result. A call passes its set for it after
    /// the fn's own, so the body sees `Param(n_sets + k)`.
    RetSlot(usize),
    /// The `k`-th fn-value set in global `g`'s type, the top level's own: what a body puts in it
    /// is `SetAdds::globals`, so checking one body changes no other body's types. Closed at link.
    Global(usize, usize),
    Closed(Vec<Member>),
}

/// The closures each fn's body adds to its set parameters, and each call (`AddedAt`) that
/// takes what its callee adds: lowering hands them from the checker to link.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SetAdds {
    /// What `f`'s body adds to its `slot`-th set.
    pub params: std::collections::HashMap<(FnId, usize), SetTy>,
    /// Each `AddedAt`'s call and slot, for a call whose callee may add anything there; one that
    /// cannot is left out and adds nothing.
    pub calls: std::collections::HashMap<AddedId, (FnRef, usize)>,
    /// What the program puts in `Global(g, k)`.
    pub globals: std::collections::HashMap<(usize, usize), SetTy>,
}

/// As derived, but a set parameter prints as `SetParam(i)`, apart from a type's `Param(i)`, so
/// the parameters a fn's IR names can be read off its text.
impl std::fmt::Debug for SetTy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SetTy::Var(v) => f.debug_tuple("Var").field(v).finish(),
            SetTy::Param(i) => f.debug_tuple("SetParam").field(i).finish(),
            SetTy::AddedAt(c) => f.debug_tuple("AddedAt").field(c).finish(),
            SetTy::RetSlot(k) => f.debug_tuple("RetSlot").field(k).finish(),
            SetTy::Global(g, k) => f.debug_tuple("Global").field(g).field(k).finish(),
            SetTy::Closed(ms) => f.debug_tuple("Closed").field(ms).finish(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Member {
    Clo(CloRef),
    Sub(SetTy),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FnRef {
    pub decl: FnId,
    pub targs: Vec<Ty>,
    pub sets: Vec<SetTy>,
    /// Which copy of a `uses` fn: 0 is the one under its contexts' defaults; `k` the one checked
    /// under the `k`-th distinct set of context values a call gave it (R09.1.4).
    pub ctx: u64,
    /// By param, the lent marks a read param's written type is given (ownership.md 3b.1):
    /// `None` where the written type stands; empty when every one does.
    pub lent: Vec<Option<Ty>>,
}

impl FnRef {
    /// A call of `decl` at its written param types.
    pub fn new(decl: FnId, targs: Vec<Ty>, sets: Vec<SetTy>, ctx: u64) -> FnRef {
        let lent = Vec::new();
        FnRef {
            decl,
            targs,
            sets,
            ctx,
            lent,
        }
    }
    /// The same fn, its type and set arguments each mapped.
    pub fn map(&self, ty: impl Fn(&Ty) -> Ty, set: impl Fn(&SetTy) -> SetTy) -> FnRef {
        FnRef {
            decl: self.decl,
            targs: self.targs.iter().map(&ty).collect(),
            sets: self.sets.iter().map(set).collect(),
            ctx: self.ctx,
            lent: (self.lent.iter()).map(|t| t.as_ref().map(&ty)).collect(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum CloRef {
    Item(FnRef),
    /// A lambda, with the type and set arguments of the fn it sits in.
    Lambda(LambdaId, Vec<Ty>, Vec<SetTy>),
}

/// A value parameter's argument: its value, or before check resolves it, the constant
/// expression written for it (`1e9 + 7`), evaluated once through `Consts::value`.
#[derive(Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum ConstArg {
    Int(i64),
    At(crate::ids::SourceId),
}

/// Substitution of type and set parameters.
pub struct Subst<'a> {
    pub tys: &'a [Ty],
    pub sets: &'a [SetTy],
}

impl Subst<'_> {
    pub fn ty(&self, t: &Ty) -> Ty {
        match t {
            Ty::Param(i) => self.tys.get(*i).cloned().unwrap_or(Ty::Error),
            Ty::Raw(e) => Ty::Raw(Box::new(self.ty(e))),
            Ty::Field(e, k) => Ty::Field(Box::new(self.ty(e)), *k),
            Ty::RangeTo(d, m, lo, k) => Ty::RangeTo(Box::new(self.ty(d)), *m, *lo, *k),
            Ty::RangeEnds { lo, hi, inclusive } => {
                let end = |e: &End| match e {
                    End::Lit(k) => End::Lit(*k),
                    End::Of(t) => match self.ty(t) {
                        Ty::Const(ConstArg::Int(k)) => End::Lit(k),
                        t => End::Of(Box::new(t)),
                    },
                    End::Global { id, within } => End::Global {
                        id: *id,
                        within: *within,
                    },
                };
                Ty::range_ends(end(lo), end(hi), *inclusive)
            }
            Ty::Ref(e) => Ty::Ref(Box::new(self.ty(e))),
            Ty::Lent(e) => Ty::Lent(Box::new(self.ty(e))),
            Ty::Mut(e) => Ty::Mut(Box::new(self.ty(e))),
            Ty::Lends(e) => Ty::Lends(Box::new(self.ty(e))),
            Ty::Struct(d, ts, ss) => Ty::Struct(
                *d,
                ts.iter().map(|t| self.ty(t)).collect(),
                ss.iter().map(|s| self.set(s)).collect(),
            ),
            Ty::Fn(ps, r, s) => Ty::Fn(
                ps.iter().map(|t| self.ty(t)).collect(),
                Box::new(self.ty(r)),
                self.set(s),
            ),
            Ty::Clo(c) => Ty::Clo(Box::new(self.clo(c))),
            other => other.clone(),
        }
    }
    pub fn set(&self, s: &SetTy) -> SetTy {
        match s {
            SetTy::Param(i) => self.sets.get(*i).cloned().unwrap_or(SetTy::Closed(vec![])),
            SetTy::RetSlot(k) => SetTy::RetSlot(*k),
            // Its call is resolved where it sits, under that fn's own parameters.
            SetTy::AddedAt(c) => SetTy::AddedAt(*c),
            // The top level's own, the same under any fn's parameters.
            SetTy::Global(g, k) => SetTy::Global(*g, *k),
            SetTy::Closed(ms) => SetTy::Closed(
                ms.iter()
                    .map(|m| match m {
                        Member::Clo(c) => Member::Clo(self.clo(c)),
                        Member::Sub(s) => Member::Sub(self.set(s)),
                    })
                    .collect(),
            ),
            SetTy::Var(v) => SetTy::Var(*v),
        }
    }
    pub fn fnref(&self, f: &FnRef) -> FnRef {
        f.map(|t| self.ty(t), |s| self.set(s))
    }
    pub fn clo(&self, c: &CloRef) -> CloRef {
        match c {
            CloRef::Item(f) => CloRef::Item(self.fnref(f)),
            CloRef::Lambda(id, ts, ss) => CloRef::Lambda(
                *id,
                ts.iter().map(|t| self.ty(t)).collect(),
                ss.iter().map(|s| self.set(s)).collect(),
            ),
        }
    }
}

/// Replaces each result slot of a signature's result type.
/// Every type parameter `t` mentions.
pub fn params_in(t: &Ty, out: &mut std::collections::BTreeSet<usize>) {
    match t {
        Ty::Param(i) => {
            out.insert(*i);
        }
        Ty::Raw(e)
        | Ty::Ref(e)
        | Ty::Lent(e)
        | Ty::Mut(e)
        | Ty::Lends(e)
        | Ty::RangeTo(e, ..)
        | Ty::Field(e, _) => params_in(e, out),
        Ty::RangeEnds { lo, hi, .. } => [lo, hi].into_iter().for_each(|e| match e {
            End::Of(t) => params_in(t, out),
            End::Lit(_) | End::Global { .. } => {}
        }),
        Ty::Struct(_, ts, _) => ts.iter().for_each(|t| params_in(t, out)),
        Ty::Fn(ps, r, _) => ps.iter().chain([&**r]).for_each(|t| params_in(t, out)),
        _ => {}
    }
}

pub fn map_slots(t: &Ty, f: &dyn Fn(usize) -> SetTy) -> Ty {
    let set = |s: &SetTy| match s {
        SetTy::RetSlot(k) => f(*k),
        other => other.clone(),
    };
    match t {
        Ty::Raw(e) => Ty::Raw(Box::new(map_slots(e, f))),
        Ty::Ref(e) => Ty::Ref(Box::new(map_slots(e, f))),
        Ty::Mut(e) => Ty::Mut(Box::new(map_slots(e, f))),
        Ty::Lends(e) => Ty::Lends(Box::new(map_slots(e, f))),
        Ty::Struct(d, ts, ss) => Ty::Struct(
            *d,
            ts.iter().map(|t| map_slots(t, f)).collect(),
            ss.iter().map(set).collect(),
        ),
        Ty::Fn(ps, r, s) => Ty::Fn(
            ps.iter().map(|t| map_slots(t, f)).collect(),
            Box::new(map_slots(r, f)),
            set(s),
        ),
        other => other.clone(),
    }
}

impl Ty {
    /// The core type `p` is.
    pub fn of_prim(p: crate::prim::Prim) -> Ty {
        use crate::prim::Prim;
        match p {
            Prim::Int => Ty::Int,
            Prim::Bool => Ty::Bool,
            Prim::Char => Ty::Char,
            Prim::U64 => Ty::U64,
            Prim::I128 => Ty::I128,
            Prim::F64 => Ty::F64,
        }
    }

    /// The core type this is, if it is one: `Int` for an integer of any range.
    pub fn prim(&self) -> Option<crate::prim::Prim> {
        use crate::prim::Prim;
        Some(match self {
            Ty::Int
            | Ty::Range(..)
            | Ty::RangeOf(_)
            | Ty::AnyRange(_)
            | Ty::RangeTo(..)
            | Ty::RangeEnds { .. } => Prim::Int,
            Ty::Bool => Prim::Bool,
            Ty::Char => Prim::Char,
            Ty::U64 => Prim::U64,
            Ty::I128 => Prim::I128,
            Ty::F64 => Prim::F64,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `0..P` of `Mod<P>` instanced at `P = 7` is the range `0..=6`; an end still a parameter
    /// keeps the other end's constant as a literal.
    #[test]
    fn a_constant_argument_ends_a_range_as_a_literal() {
        let ends = |lo, hi| Ty::RangeEnds {
            lo,
            hi,
            inclusive: false,
        };
        let p = |i| End::Of(Box::new(Ty::Param(i)));
        let seven = [Ty::Const(ConstArg::Int(7)), Ty::Param(1)];
        let sub = Subst {
            tys: &seven,
            sets: &[],
        };
        assert_eq!(sub.ty(&ends(End::Lit(0), p(0))), Ty::Range(0, 6));
        assert_eq!(sub.ty(&ends(p(0), p(1))), ends(End::Lit(7), p(1)));
    }

    /// A lambda's id reads back from its printed form, whichever body owns it.
    #[test]
    fn a_lambda_id_reads_back_what_it_prints() {
        let no = crate::ids::ItemNo(5);
        let ids = [
            (BodyOf::Top, ":2:3"),
            (BodyOf::Fn(FnId(no)), "5:2:3"),
            (BodyOf::Const(no), "c5:2:3"),
        ];
        for (owner, text) in ids {
            let id = LambdaId {
                owner,
                copy: 2,
                n: 3,
            };
            assert_eq!(format!("{id:?}"), format!("LambdaId({text})"));
            assert_eq!(text.parse::<LambdaId>(), Ok(id), "{text}");
        }
    }

    #[test]
    fn a_fn_value_holds_an_address_and_is_copied() {
        let fields = |t: &Ty| match t {
            Ty::Struct(StructId(crate::ids::ItemNo(0)), ..) => {
                vec![Ty::Int, Ty::Fn(vec![], Box::new(Ty::Int), SetTy::Var(0))]
            }
            Ty::Struct(..) => vec![Ty::Raw(Box::new(Ty::Int))],
            _ => vec![],
        };
        let with_fn = Ty::Struct(StructId(crate::ids::ItemNo(0)), vec![], vec![]);
        let with_raw = Ty::Struct(StructId(crate::ids::ItemNo(1)), vec![], vec![]);
        assert_eq!(Ty::Int.holds(&fields, 0), Holds::Nothing);
        assert_eq!(with_fn.holds(&fields, 0), Holds::Address);
        assert!(with_fn.copied(&fields));
        assert_eq!(with_raw.holds(&fields, 0), Holds::Storage);
        assert!(!with_raw.copied(&fields) && !Ty::Param(0).copied(&fields));
    }
}

macro_rules! numbered {
    ($($t:ident),*) => {$(
        impl crate::ids::Numbered for $t {
            fn no(self) -> crate::ids::ItemNo {
                self.0
            }
            fn of(n: crate::ids::ItemNo) -> Self {
                $t(n)
            }
        }
    )*};
}
numbered!(FnId, StructId, TraitId, TopValueId, ImplId);

/// What a value holds, the one answer to "is it plain" and "does it hold storage" (R1).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Holds {
    /// No part of it lives on the heap or points at another value: it is plain, and a copy of
    /// it never affects the original.
    Nothing,
    /// It points at a value another frame owns (a `Ref` or a lent slot), and owns no storage:
    /// a closure with only lent captures releases nothing, as its captures are the caller's.
    Address,
    /// A `Raw` handle in it or in a part: what a copy counts and a drop releases.
    Storage,
}

/// A variable an expression reads.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum VarRef {
    Local(LocalId),
    Global(LocalId),
    /// A program-wide value by its key: link gives it a global.
    Named(Named),
}

/// A program-wide value named by key until link numbers it: a library `const` (given a global
/// when an instance reads it) or a top-level value.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Named {
    Const(crate::ids::ItemNo),
    Top(crate::ty::TopValueId),
}

/// Whether a recursion through walks grew its type arguments: one of them holds, inside it, what
/// it was, built from other types, where the fn was reached before: each round walks a larger
/// type (R08.2.13). A type built from none, like `()` closing a pack, grows nothing.
pub fn grew(t: &[Ty], t0: &[Ty]) -> bool {
    fn holds(t: &Ty, u: &Ty) -> bool {
        t == u
            || match t {
                Ty::Raw(e)
                | Ty::Ref(e)
                | Ty::Lent(e)
                | Ty::Mut(e)
                | Ty::Lends(e)
                | Ty::RangeTo(e, ..) => holds(e, u),
                Ty::Struct(_, ts, _) => ts.iter().any(|e| holds(e, u)),
                Ty::Fn(ps, r, _) => ps.iter().any(|e| holds(e, u)) || holds(r, u),
                Ty::Int
                | Ty::Range(..)
                | Ty::RangeOf(_)
                | Ty::AnyRange(_)
                | Ty::RangeEnds { .. }
                | Ty::Const(_)
                | Ty::Bool
                | Ty::Char
                | Ty::U64
                | Ty::I128
                | Ty::F64
                | Ty::Unit
                | Ty::Clo(_)
                | Ty::Param(_)
                | Ty::Field(..)
                | Ty::Dom(_)
                | Ty::Var(_)
                | Ty::Error => false,
            }
    }
    let compound = |u: &Ty| match u {
        Ty::Struct(_, ts, _) => !ts.is_empty(),
        Ty::Raw(_) | Ty::Ref(_) | Ty::Lent(_) | Ty::Mut(_) | Ty::Lends(_) | Ty::RangeTo(..) | Ty::Fn(..) => true,
        Ty::Int
        | Ty::Range(..)
        | Ty::RangeOf(_)
        | Ty::AnyRange(_)
        | Ty::RangeEnds { .. }
        | Ty::Const(_)
        | Ty::Bool
        | Ty::Char
        | Ty::U64
        | Ty::I128
        | Ty::F64
        | Ty::Unit
        | Ty::Clo(_)
        | Ty::Param(_)
        | Ty::Field(..)
        | Ty::Dom(_)
        | Ty::Var(_)
        | Ty::Error => false,
    };
    // Each argument holds its earlier one, and one is larger: a pack's walk that drops its
    // head while another argument holds a field is no growth.
    let pairs = || t.iter().zip(t0);
    pairs().all(|(t, u)| holds(t, u)) && pairs().any(|(t, u)| t != u && compound(u))
}

impl Ty {
    /// A fn type's result as a value: `R` of `A -> lends R` (R05.10.18).
    pub fn result(&self) -> &Ty {
        match self {
            Ty::Lends(r) => r,
            r => r,
        }
    }
    /// The lambdas `self` names, into `out`: an instance's type arguments name the closures its
    /// caller hands it. A set's members are not walked.
    pub fn lambdas(&self, out: &mut Vec<LambdaId>) {
        match self {
            Ty::Raw(e)
            | Ty::Ref(e)
            | Ty::Lent(e)
            | Ty::Mut(e)
            | Ty::Lends(e)
            | Ty::RangeTo(e, ..) => e.lambdas(out),
            Ty::Field(e, _) => e.lambdas(out),
            Ty::Struct(_, ts, _) => ts.iter().for_each(|t| t.lambdas(out)),
            Ty::Fn(ps, r, _) => {
                ps.iter().for_each(|t| t.lambdas(out));
                r.lambdas(out);
            }
            Ty::Clo(c) => match &**c {
                CloRef::Item(f) => f.targs.iter().for_each(|t| t.lambdas(out)),
                CloRef::Lambda(id, ts, _) => {
                    out.push(*id);
                    ts.iter().for_each(|t| t.lambdas(out));
                }
            },
            Ty::RangeEnds { lo, hi, .. } => {
                for e in [lo, hi] {
                    if let End::Of(t) = e {
                        t.lambdas(out);
                    }
                }
            }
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
            | Ty::Error => {}
        }
    }
}
