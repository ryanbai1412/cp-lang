//! Contract 5's output: the instances of a whole program and the concrete types they use.
use crate::ir::*;
use crate::msg::Msg;
pub use crate::ty::IntCell;
use crate::ty::*;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum CTy {
    Int,
    Bool,
    Char,
    U64,
    I128,
    F64,
    Unit,
    Raw(Box<CTy>),
    Ref(Box<CTy>),
    /// A slot that points at a heap value it does not own (`Ty::Lent`).
    Lent(Box<CTy>),
    /// Instance keys and shapes clone the same nested arguments at every field walk.
    Struct(StructId, StructArgs, Vec<CSet>),
    /// A function value: its parameter and result types as the checker gave them, and one of
    /// these closures. The order is the tag.
    Fn(Vec<CTy>, Box<CTy>, CSet),
    /// One closure: its captures.
    Clo(Box<InstKey>),
    /// A domain declared in a body. Its values are positions; its size is a run-time value.
    Dom(crate::ty::DomId),
    /// `lo..=hi` as a type argument: `MemoArray<0..=90, V>` is an instance of its own, whose
    /// `K.count` is 91. A value of it is an `Int`.
    Range(i64, i64),
    /// The storage width of a range. Loads and arithmetic still use Int.
    Packed(IntCell),
    /// `lo..=D.m + k` as a type argument, `m` the `Domain` getter `Ty::RangeTo` names:
    /// `Tree<V>`'s `[0..V.count - 1]` axis. Its count is `D`'s plus `k - lo + 1`; a value of it
    /// is an `Int`.
    RangeTo(Box<CTy>, FnId, i64, i64),
    /// A value parameter's argument (`Ty::Const`): `Mod<998_244_353>` is an instance of its own.
    Const(i64),
    Error,
}
impl CTy {
    /// The checker's type this linked type is, the one form an impl lookup reads (decls'
    /// `ImplChoice`): every part an impl head or bound can see is kept, ranges with their
    /// getter, closures with their instance's fn and arguments; only `Lent`, a mark on slots
    /// and never on a type an impl names, goes.
    /// `None` when a part is in error.
    pub fn to_ty(&self) -> Option<Ty> {
        self.conv(None)
    }
    /// The type an impl lookup reads: a part in error is open, a `Ty::Var` no impl head
    /// refuses, as the checker's lookups read a part not known yet.
    pub fn to_lookup_ty(&self) -> Ty {
        self.conv(Some(&Ty::Var(usize::MAX)))
            .expect("an open part converts")
    }
    fn conv(&self, open: Option<&Ty>) -> Option<Ty> {
        let all = |ts: &[CTy]| ts.iter().map(|t| t.conv(open)).collect::<Option<Vec<_>>>();
        let sets = |ss: &[CSet]| {
            ss.iter()
                .map(|s| set_ty(s, open))
                .collect::<Option<Vec<_>>>()
        };
        Some(match self {
            CTy::Int | CTy::Packed(_) => Ty::Int,
            CTy::Bool => Ty::Bool,
            CTy::Char => Ty::Char,
            CTy::U64 => Ty::U64,
            CTy::I128 => Ty::I128,
            CTy::F64 => Ty::F64,
            CTy::Unit => Ty::Unit,
            CTy::Raw(t) => Ty::Raw(Box::new(t.conv(open)?)),
            CTy::Ref(t) => Ty::Ref(Box::new(t.conv(open)?)),
            CTy::Lent(t) => t.conv(open)?,
            CTy::Struct(s, ts, ss) => Ty::Struct(*s, all(ts)?, sets(ss)?),
            CTy::Fn(ps, r, s) => Ty::Fn(all(ps)?, Box::new(r.conv(open)?), set_ty(s, open)?),
            CTy::Clo(k) => Ty::Clo(Box::new(
                clo_ref(k, open)?.expect("a closure's instance is a fn"),
            )),
            CTy::Dom(i) => Ty::Dom(i.clone()),
            CTy::Range(lo, hi) => Ty::Range(*lo, *hi),
            CTy::RangeTo(d, m, lo, k) => Ty::RangeTo(Box::new(d.conv(open)?), *m, *lo, *k),
            CTy::Const(k) => Ty::Const(ConstArg::Int(*k)),
            CTy::Error => return open.cloned(),
        })
    }

    pub fn unlent(&self) -> &CTy {
        match self {
            CTy::Lent(t) => t,
            t => t,
        }
    }
}

/// Declared type arguments identify the source type. A record with
/// additional borrows in concrete fields also keys its instances by the
/// specialized field types. Only declared arguments participate in lookup.
#[derive(Clone, Default, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct StructArgs {
    all: Arc<[CTy]>,
    arity: usize,
}

impl StructArgs {
    pub fn new(all: Arc<[CTy]>, arity: usize) -> Self {
        Self {
            arity: arity.min(all.len()),
            all,
        }
    }

    pub fn fields(&self) -> &[CTy] {
        &self.all[self.arity..]
    }

    /// Every nested type, including specialized fields, for structural walks.
    pub fn all(&self) -> &[CTy] {
        &self.all
    }

    pub fn map(&self, f: impl Fn(&CTy) -> CTy) -> Self {
        Self::new(self.all.iter().map(f).collect(), self.arity)
    }
}

impl std::ops::Deref for StructArgs {
    type Target = [CTy];
    fn deref(&self) -> &[CTy] {
        &self.all[..self.arity]
    }
}

pub type CSet = Vec<InstKey>;
/// A linked closure set as the checker's closed set of those closures (`CTy::to_ty`).
fn set_ty(s: &CSet, open: Option<&Ty>) -> Option<SetTy> {
    let ks: Vec<Option<CloRef>> = s.iter().map(|k| clo_ref(k, open)).collect::<Option<_>>()?;
    Some(SetTy::Closed(
        ks.into_iter().flatten().map(Member::Clo).collect(),
    ))
}
/// The closure an instance is: its fn or lambda with its arguments, `None` inside for a program
/// root; `None` when an argument is in error.
fn clo_ref(k: &InstKey, open: Option<&Ty>) -> Option<Option<CloRef>> {
    let targs: Vec<Ty> = k
        .targs
        .iter()
        .map(|t| t.conv(open))
        .collect::<Option<_>>()?;
    let sets: Vec<SetTy> = k
        .sets
        .iter()
        .map(|s| set_ty(s, open))
        .collect::<Option<_>>()?;
    let item = |decl, ctx| CloRef::Item(FnRef::new(decl, targs.clone(), sets.clone(), ctx));
    Some(match k.func {
        // A lent-shape copy is its fn called with those shapes (ownership.md 3b.1).
        FuncKey::Decl(f) | FuncKey::Lent(f, _) => Some(item(f, 0)),
        FuncKey::Ctx(f, c) => Some(item(f, c)),
        FuncKey::Lambda(l) => Some(CloRef::Lambda(l, targs, sets)),
        FuncKey::Main | FuncKey::Case | FuncKey::Const(_) => None,
    })
}
#[derive(Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct InstKey {
    pub func: FuncKey,
    pub targs: Vec<CTy>,
    pub sets: Vec<CSet>,
    /// The checks the instance keeps, absolute: it picks each tagged check's arm (W3c).
    pub checks: cpl_base::build::Checks,
}

/// The event edges selected by reach. Traced instances share this immutable
/// input. Hash it once for query keys, retaining structural equality.
#[derive(PartialEq, Eq)]
pub struct Trace {
    shown: BTreeMap<CTy, InstKey>,
    entries: BTreeMap<FnId, crate::ids::SourceId>,
    hash: crate::ids::ItemNo,
}

impl Trace {
    pub fn new(
        shown: BTreeMap<CTy, InstKey>,
        entries: BTreeMap<FnId, crate::ids::SourceId>,
    ) -> Self {
        let hash = crate::ids::ItemNo::of_key(0, &(&shown, &entries));
        Self {
            shown,
            entries,
            hash,
        }
    }

    pub fn shown(&self) -> &BTreeMap<CTy, InstKey> {
        &self.shown
    }

    /// Only ordinary user declarations have entry and exit points (Rtrace.2).
    pub fn entry(&self, f: &Func<CTy>) -> Option<(FnId, &crate::ids::SourceId)> {
        let (FuncKey::Decl(id) | FuncKey::Ctx(id, _)) = f.key else {
            return None;
        };
        f.region.is_none().then_some((id, self.entries.get(&id)?))
    }
}

impl std::hash::Hash for Trace {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.hash.hash(state);
    }
}

#[derive(Clone)]
pub struct Program {
    pub insts: Vec<Func<CTy>>,
    pub index: BTreeMap<InstKey, usize>,
    pub trace: Option<Arc<Trace>>,
    pub main: usize,
    /// Global slots assigned to library constants at reach.
    pub consts: BTreeMap<cpl_base::ids::ItemNo, usize>,
    pub globals: Vec<CTy>,
    /// Each global's name and whether it is a top-level binding of the file, as lowered.
    pub global_rows: Vec<crate::ir::GlobalRow>,
    /// Each domain's lowered row: where its size and first position live, its owner and impls.
    pub domains: std::collections::BTreeMap<crate::ty::DomId, crate::whole::Dom>,
    pub structs: BTreeMap<CTy, Vec<CTy>>,
    /// An enum's payload struct per variant: its value is one of them, with a tag saying which.
    pub sums: BTreeMap<CTy, Vec<CTy>>,
    /// Each type whose representation is an earlier type's, mapped to that type: link's
    /// canonicalization decides it once, and no backend tells the two apart.
    pub shares: BTreeMap<CTy, CTy>,
    /// The sites of the user's file and libraries a trap can name, once each: origin `o` is `origins[o - 1]`,
    /// and 0 is none (`Func::origins`).
    pub origins: Vec<crate::ids::SourceId>,
    /// Each instance's hidden leading params: the domain value each is handed, and its local.
    pub hidden: Vec<Vec<(crate::whole::DomValue, usize)>>,
    pub errors: Vec<Msg>,
    /// The instance growth link found: a fact, which the driver says (R08.2.10, R08.2.13).
    pub growth: Vec<Growth>,
}
/// Instances that grow without end, as link found them.
#[derive(Clone, PartialEq, Debug)]
pub enum Growth {
    /// A closure would store its own environment by value.
    Capture { at: Option<crate::ids::SourceId> },
    /// A recursive call uses a fresh domain from the same body.
    OwnDomain {
        name: String,
        domain: String,
        at: Option<FnId>,
    },
    /// Fn `name` made past link's limit through a trait's fn, declared at `at`.
    Dispatch { name: String, at: Option<FnId> },
}
impl Program {
    /// Where origin `o` is; `None` for 0.
    pub fn origin(&self, o: u32) -> Option<&crate::ids::SourceId> {
        self.origins.get((o as usize).checked_sub(1)?)
    }
    /// The type whose representation a value of `t` has.
    pub fn rep<'a>(&'a self, t: &'a CTy) -> &'a CTy {
        self.shares.get(t).unwrap_or(t)
    }
    /// What a value of `t` holds: a struct's fields, or an enum's payloads.
    pub fn parts(&self, t: &CTy) -> Vec<CTy> {
        parts(&self.structs, &self.sums, t)
    }
    /// What a value of type `t` holds (`holds`).
    pub fn holds(&self, t: &CTy) -> Holds {
        holds(
            &|s| self.parts(s),
            &|k| {
                (self.index.get(k))
                    .and_then(|&i| self.insts.get(i))
                    .map(|_| self.captures(k))
            },
            t,
        )
    }
    /// Whether a value of type `t` holds storage: what a copy counts and a drop releases.
    pub fn stores(&self, t: &CTy) -> bool {
        self.holds(t) == Holds::Storage
    }
    /// R1: whether a value of type `t` is plain: it holds neither storage nor an address, so
    /// using it lends nothing. A view, or a closure over a heap local, is copied but lends its
    /// source (R05.10.1-2), so ownership asks this, not `copied`, for what a value borrows.
    pub fn plain(&self, t: &CTy) -> bool {
        self.holds(t) == Holds::Nothing
    }
    /// R1: whether using a value of type `t` copies it rather than moving it: it owns no
    /// storage, so a fn value that captures by reference is copied (R05.10.1-2).
    pub fn copied(&self, t: &CTy) -> bool {
        self.holds(t) != Holds::Storage
    }
    /// The call signature of a closure in program numbering.
    pub fn member(&self, k: &InstKey) -> ClosureMember {
        let &i = self.index.get(k)?;
        let views = &self.insts.get(i)?.views;
        let caps = self
            .captures(k)
            .into_iter()
            .enumerate()
            .map(|(j, t)| (views.get(j).copied().unwrap_or(false), t))
            .collect();
        Some((i, caps))
    }
    /// The types of what closure `k` captures.
    pub fn captures(&self, k: &InstKey) -> Vec<CTy> {
        let f = &self.insts[self.index[k]];
        f.params[..f.n_captures]
            .iter()
            .map(|(l, _)| f.locals[*l].clone())
            .collect()
    }
}

/// An instance's number and each capture's view flag and type, when linked.
pub type ClosureMember = Option<(usize, Vec<(bool, CTy)>)>;

/// Both calls and walks pass the closure's fields according to the member's
/// parameter modes. A view reads the field in place and never takes a copy.
pub fn capture_args(env: &Place, caps: Vec<(bool, CTy)>) -> Vec<Arg<CTy>> {
    caps.into_iter()
        .enumerate()
        .map(|(j, (view, ty))| {
            let at = Place::Field(Box::new(env.clone()), j);
            if view {
                Arg::View(at)
            } else {
                Arg::Value(Expr {
                    kind: EK::Copy(at),
                    ty,
                    site: 0,
                })
            }
        })
        .collect()
}

/// A struct's fields, then a sum's payloads.
pub fn parts(
    structs: &BTreeMap<CTy, Vec<CTy>>,
    sums: &BTreeMap<CTy, Vec<CTy>>,
    t: &CTy,
) -> Vec<CTy> {
    let mut out = structs.get(t).cloned().unwrap_or_default();
    out.extend(sums.get(t).into_iter().flatten().cloned());
    out
}

/// R1: what a value of type `t` holds. A fn value holds what its closures capture. Ownership
/// places drops and copies by it and a backend counts a copy by it, so all of them agree on
/// which values are plain and which own. A recursive capture or a closure with no instance
/// yet (link has not made it, or stopped) conservatively holds storage.
pub fn holds(
    parts: &dyn Fn(&CTy) -> Vec<CTy>,
    captures: &dyn Fn(&InstKey) -> Option<Vec<CTy>>,
    t: &CTy,
) -> Holds {
    cpl_ty::walk::fold(
        t,
        Holds::Storage,
        |_| (0, 0),
        |_, _| false,
        |t, visit| {
            let mut most = |ts: &[CTy]| ts.iter().map(&mut *visit).max().unwrap_or(Holds::Nothing);
            let mut clo = |k: &InstKey| captures(k).map_or(Holds::Storage, |cs| most(&cs));
            match t {
                CTy::Raw(_) => Holds::Storage,
                CTy::Int
                | CTy::Bool
                | CTy::Char
                | CTy::U64
                | CTy::I128
                | CTy::F64
                | CTy::Unit
                | CTy::Dom(_)
                | CTy::Packed(_)
                | CTy::Range(..)
                | CTy::RangeTo(..)
                | CTy::Const(_) => Holds::Nothing,
                CTy::Ref(_) | CTy::Lent(_) | CTy::Error => Holds::Address,
                CTy::Struct(..) => most(&parts(t)),
                CTy::Clo(k) => clo(k),
                CTy::Fn(_, _, ms) => ms.iter().map(clo).max().unwrap_or(Holds::Nothing),
            }
        },
    )
}

/// Whether a value of type `t` holds storage (`holds`).
pub fn stores(
    parts: &dyn Fn(&CTy) -> Vec<CTy>,
    captures: &dyn Fn(&InstKey) -> Option<Vec<CTy>>,
    t: &CTy,
) -> bool {
    holds(parts, captures, t) == Holds::Storage
}

/// R1: whether a value of type `t` is plain (`holds`).
pub fn plain(
    parts: &dyn Fn(&CTy) -> Vec<CTy>,
    captures: &dyn Fn(&InstKey) -> Option<Vec<CTy>>,
    t: &CTy,
) -> bool {
    holds(parts, captures, t) == Holds::Nothing
}

/// R1: the type of the slot a value of `t` is lent in, in an instance: a plain value lent is copied,
/// as nothing it holds can be kept past the lend. A fn value is plain when what it captures is.
pub fn lent_slot(
    t: CTy,
    parts: &dyn Fn(&CTy) -> Vec<CTy>,
    captures: &dyn Fn(&InstKey) -> Option<Vec<CTy>>,
) -> CTy {
    match plain(parts, captures, &t) {
        true => t,
        false => CTy::Lent(Box::new(t)),
    }
}

#[cfg(test)]
mod tests {
    use super::lent_slot_tests::dom;
    use super::*;

    fn key(n: &str) -> InstKey {
        InstKey {
            func: FuncKey::Main,
            targs: vec![CTy::Range(0, n.len() as i64)],
            sets: vec![],
            checks: cpl_base::build::Checks::CHECKED,
        }
    }

    #[test]
    fn field_layouts_distinguish_instances_but_share_an_impl_head() {
        let s = StructId(crate::ids::ItemNo(0));
        let args = StructArgs::new(Arc::from([CTy::Int]), 1);
        let declared = CTy::Struct(s, args, vec![]);
        let fields = StructArgs::new(Arc::from([CTy::Int, CTy::Lent(Box::new(CTy::Bool))]), 1);
        let specialized = CTy::Struct(s, fields, vec![]);
        assert_ne!(declared, specialized);
        assert_eq!(declared.to_ty(), specialized.to_ty());
    }

    /// Impl choice reads a linked type through `to_ty`, so it keeps each part a head can
    /// fit: the struct and its arguments, a range's ends, and the getter a `RangeTo` names.
    #[test]
    fn to_ty_keeps_what_an_impl_head_fits() {
        let s = crate::ty::StructId(crate::ids::ItemNo(3));
        let cs = [
            CTy::Int,
            CTy::U64,
            CTy::Raw(Box::new(CTy::Int)),
            CTy::Ref(Box::new(CTy::Bool)),
            CTy::Struct(s, StructArgs::new(Arc::from([CTy::Int]), 1), vec![]),
            CTy::Struct(s, StructArgs::new(Arc::from([CTy::Bool]), 1), vec![]),
            CTy::Fn(vec![CTy::Int], Box::new(CTy::Bool), vec![]),
            CTy::Dom(dom(2)),
            CTy::Range(0, 5),
            CTy::Range(0, 6),
            CTy::RangeTo(
                Box::new(CTy::Dom(dom(1))),
                FnId(crate::ids::ItemNo(4)),
                0,
                1,
            ),
            CTy::RangeTo(
                Box::new(CTy::Dom(dom(1))),
                FnId(crate::ids::ItemNo(5)),
                0,
                1,
            ),
        ];
        let ts: Vec<Ty> = cs.iter().map(|c| c.to_ty().unwrap()).collect();
        for (i, a) in ts.iter().enumerate() {
            for b in &ts[i + 1..] {
                assert_ne!(a, b);
            }
        }
        assert_eq!(ts[4], Ty::Struct(s, vec![Ty::Int], vec![]));
        assert_eq!(
            ts[10],
            Ty::RangeTo(Box::new(Ty::Dom(dom(1))), FnId(crate::ids::ItemNo(4)), 0, 1)
        );
        // A constant argument is a type of its own, never the singleton range of its value.
        let k = CTy::Const(5).to_ty();
        assert_eq!(k, Some(Ty::Const(ConstArg::Int(5))));
        assert_ne!(k, CTy::Range(5, 5).to_ty());
        assert_ne!(k, CTy::Const(6).to_ty());
        assert_eq!(CTy::Lent(Box::new(CTy::Int)).to_ty(), Some(Ty::Int));
        // A type in error has no checker type: an impl lookup over it finds nothing.
        assert_eq!(
            CTy::Struct(s, StructArgs::new(Arc::from([CTy::Error]), 1), vec![]).to_ty(),
            None
        );
    }

    /// A fn value is plain exactly when what it captures is (R1), and holds storage exactly when
    /// a capture does: one answer for ownership's copies and drops and the engine's counts.
    #[test]
    fn a_fn_value_holds_what_it_captures() {
        let (ints, list, unmade) = (key("a"), key("ab"), key("abc"));
        let caps = |k: &InstKey| match k.targs[0] {
            CTy::Range(_, 1) => Some(vec![CTy::Int, CTy::Bool]),
            CTy::Range(_, 2) => Some(vec![CTy::Int, CTy::Raw(Box::new(CTy::Int))]),
            _ => None,
        };
        let parts = |_: &CTy| Vec::new();
        let at = |t: &CTy| holds(&parts, &caps, t);
        let clo = |k: &InstKey| CTy::Clo(Box::new(k.clone()));
        assert_eq!(at(&clo(&ints)), Holds::Nothing);
        assert_eq!(at(&clo(&list)), Holds::Storage);
        assert_eq!(at(&clo(&unmade)), Holds::Storage);
        let both = CTy::Fn(vec![], Box::new(CTy::Int), vec![ints.clone(), list]);
        assert!(stores(&parts, &caps, &both) && !plain(&parts, &caps, &both));
        let one = CTy::Fn(vec![], Box::new(CTy::Int), vec![ints]);
        assert!(plain(&parts, &caps, &one) && !stores(&parts, &caps, &one));
        assert_eq!(at(&CTy::Ref(Box::new(CTy::Int))), Holds::Address);
    }

    /// A view holds its source's address: copied, not moved, yet not plain, as it lends it.
    #[test]
    fn a_view_is_copied_but_lends() {
        let caps = |_: &InstKey| None;
        let view = CTy::Struct(
            StructId(crate::ids::ItemNo(0)),
            StructArgs::default(),
            vec![],
        );
        let parts = |t: &CTy| match t {
            CTy::Struct(..) => vec![CTy::Ref(Box::new(CTy::Raw(Box::new(CTy::Int)))), CTy::Int],
            _ => Vec::new(),
        };
        assert_eq!(holds(&parts, &caps, &view), Holds::Address);
        assert!(!plain(&parts, &caps, &view) && !stores(&parts, &caps, &view));
    }
}

#[cfg(test)]
mod lent_slot_tests {
    use super::*;
    use crate::ir::FuncKey;

    /// A fn value lent is copied when what it captures is plain, and lent in a slot when it
    /// captures an address or storage (R05.10.1-2): its real captures decide, not a stub.
    #[test]
    fn a_fn_value_lent_is_copied_when_its_captures_are_plain() {
        let key = |n: i64| InstKey {
            func: FuncKey::Main,
            targs: vec![CTy::Range(0, n)],
            sets: vec![],
            checks: cpl_base::build::Checks::CHECKED,
        };
        let caps = |k: &InstKey| match k.targs[0] {
            CTy::Range(0, 0) => Some(vec![CTy::Int, CTy::Bool]),
            _ => Some(vec![CTy::Ref(Box::new(CTy::Int))]),
        };
        let none = |_: &CTy| Vec::new();
        let plain = CTy::Clo(Box::new(key(0)));
        let lending = CTy::Clo(Box::new(key(1)));
        assert_eq!(lent_slot(plain.clone(), &none, &caps), plain);
        assert_eq!(
            lent_slot(lending.clone(), &none, &caps),
            CTy::Lent(Box::new(lending))
        );
    }

    pub(super) fn dom(nth: u32) -> crate::ty::DomId {
        crate::ty::DomId {
            item: crate::ids::ItemId::file(crate::ids::FileId::new("t.cp"), "t".into()),
            body: None,
            nth,
        }
    }
}
