//! One item's generic bodies as own's walk sees them (R7): a fn's lowered body and the lambdas
//! it makes, by key; any other body is read only through its [`BodyFacts`]. What a type
//! parameter holds is its caller's to know (R05.5.3).

use crate::facts::{BodyFacts, Facts};
use crate::inputs::Cx;
use cpl_ir::ir::{Func, FuncKey, Target};
use cpl_ty::ty::{AddedId, CloRef, FnId, FnRef, Holds, Member, SetTy, Subst, Ty};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

type Contribution = Arc<(FnRef, SetTy)>;

/// Answers from the scope's facts, shared only within this check.
#[derive(Default)]
struct FactCache {
    bodies: BTreeMap<FuncKey, Option<Arc<BodyFacts>>>,
    /// Store the unspecialized contribution. Each path still resolves the
    /// parameters against its own caller's arguments.
    contributions: BTreeMap<AddedId, Option<Contribution>>,
}

/// Set arguments are written in the caller. Follow them lazily, without
/// specializing closure type arguments in a generic body.
pub(crate) struct SetArgs<'a> {
    pub sets: &'a [SetTy],
    pub caller: Option<&'a SetArgs<'a>>,
}

pub(crate) struct Bodies<'a> {
    pub d: &'a dyn Cx,
    /// Where the checks say their decisions (`--log own`).
    pub log: cpl_base::log::Log<'a>,
    pub funcs: Vec<&'a Func<Ty>>,
    index: BTreeMap<FuncKey, usize>,
    globals: Vec<Ty>,
    rows: Vec<cpl_ir::ir::GlobalRow>,
    main: usize,
    /// The type parameters plain in the body being walked (`Cx::copy_params`, R05.2.4).
    copy: std::cell::RefCell<BTreeSet<usize>>,
    /// What the scope's other bodies do, as their items' facts say.
    ext: &'a dyn Facts,
    cache: std::cell::RefCell<FactCache>,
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
        globals: &[cpl_ir::ir::GlobalDecl<Ty>],
        ext: &'a dyn Facts,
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
            globals: globals.iter().map(|g| g.ty.clone()).collect(),
            rows: globals.iter().map(|g| g.row.clone()).collect(),
            main,
            copy: Default::default(),
            ext,
            cache: Default::default(),
        }
    }
    /// What the scope's bodies put in global `g`'s `k`-th fn-value set (R05.10.17).
    pub(crate) fn global_set(&self, g: usize, k: usize) -> Option<SetTy> {
        self.ext.global_set(g, k)
    }
    /// Body `k`'s facts: what calling it or holding it as a value tells its reader.
    pub(crate) fn facts(&self, k: &FuncKey) -> Option<Arc<BodyFacts>> {
        if let Some(f) = self.cache.borrow().bodies.get(k) {
            return f.clone();
        }
        let f = self.ext.body(k);
        self.cache.borrow_mut().bodies.insert(k.clone(), f.clone());
        f
    }
    /// Whether calling lambda `k`'s fn value returns a value borrowing what it uses (R05.10.18).
    pub(crate) fn lent_result(&self, k: &FuncKey) -> bool {
        matches!(k, FuncKey::Lambda(_)) && self.ext.lent_result(k)
    }
    fn contribution(&self, at: AddedId) -> Option<Contribution> {
        if let Some(c) = self.cache.borrow().contributions.get(&at) {
            return c.clone();
        }
        let contribution = self.ext.added_set(at).map(Arc::new);
        self.cache
            .borrow_mut()
            .contributions
            .insert(at, contribution.clone());
        contribution
    }
    /// Possible bodies of a fn value before specialization. A call's result
    /// set is filled by the callee, in terms of the sets passed at that call.
    /// Visit each global once and stop recursive call edges on the active path.
    pub(crate) fn members(&self, set: &SetTy) -> BTreeSet<FuncKey> {
        self.members_at(set, None)
    }

    pub(crate) fn members_at(&self, set: &SetTy, args: Option<&SetArgs<'_>>) -> BTreeSet<FuncKey> {
        let mut out = BTreeSet::new();
        self.collect(
            set,
            args,
            &mut out,
            &mut BTreeSet::new(),
            &mut BTreeSet::new(),
        );
        out
    }

    fn collect(
        &self,
        set: &SetTy,
        args: Option<&SetArgs<'_>>,
        out: &mut BTreeSet<FuncKey>,
        calls: &mut BTreeSet<AddedId>,
        globals: &mut BTreeSet<(usize, usize)>,
    ) {
        match set {
            SetTy::Closed(ms) => {
                for m in ms {
                    match m {
                        Member::Clo(c) => {
                            out.insert(Self::closure_key(c));
                        }
                        Member::Sub(s) => self.collect(s, args, out, calls, globals),
                    }
                }
            }
            SetTy::Global(g, k) => {
                if globals.insert((*g, *k)) {
                    if let Some(s) = self.global_set(*g, *k) {
                        self.collect(&s, None, out, calls, globals);
                    }
                }
            }
            SetTy::AddedAt(at) => {
                if calls.insert(*at) {
                    if let Some((call, added)) = self.contribution(*at).as_deref() {
                        let frame = SetArgs {
                            sets: &call.sets,
                            caller: args,
                        };
                        self.collect(added, Some(&frame), out, calls, globals);
                    }
                    calls.remove(at);
                }
            }
            SetTy::Param(i) => {
                if let Some(frame) = args {
                    if let Some(s) = frame.sets.get(*i) {
                        self.collect(s, frame.caller, out, calls, globals);
                    }
                }
            }
            SetTy::Var(_) | SetTy::Open | SetTy::RetSlot(_) => {}
        }
    }

    /// Whether a value of type `t` can hold a fn value.
    pub(crate) fn has_fn(&self, t: &Ty) -> bool {
        t.fold_layout(false, |t, visit| match t {
            Ty::Fn(..) | Ty::Clo(_) => true,
            Ty::Struct(s, args, _) => {
                args.iter().any(&mut *visit)
                    || self.d.fields(*s).iter().any(|(_, f)| visit(f))
                    || self
                        .d
                        .payloads(*s)
                        .into_iter()
                        .any(|p| visit(&Ty::Struct(p, vec![], vec![])))
            }
            Ty::Raw(x) | Ty::Lent(x) | Ty::Ref(x) | Ty::Mut(x) | Ty::Lends(x) => visit(x),
            Ty::Int
            | Ty::Bool
            | Ty::Char
            | Ty::U64
            | Ty::I128
            | Ty::F64
            | Ty::Unit
            | Ty::Range(..)
            | Ty::RangeOf(_)
            | Ty::AnyRange(_)
            | Ty::RangeTo(..)
            | Ty::RangeEnds { .. }
            | Ty::Const(_)
            | Ty::Param(_)
            | Ty::Walked(..)
            | Ty::Dom(_)
            | Ty::Var(_)
            | Ty::Error(_)
            | Ty::Hole => false,
        })
    }
    /// Global `g`'s binding facts.
    pub(crate) fn row(&self, g: usize) -> Option<&cpl_ir::ir::GlobalRow> {
        self.rows.get(g)
    }
    fn holds(&self, t: &Ty) -> Holds {
        self.holds_with_error(t, Holds::Address)
    }
    /// A failed field is conservatively an address for ownership, but not
    /// evidence of a borrow by itself. Only discount it for a follow-on
    /// diagnostic, never for the ownership facts of the program.
    pub(crate) fn borrow_only_from_error(&self, result: &Ty) -> bool {
        self.holds(result) == Holds::Address
            && self.holds_with_error(result, Holds::Nothing) == Holds::Nothing
    }
    fn holds_with_error(&self, t: &Ty, error: Holds) -> Holds {
        t.fold_layout(Holds::Storage, |t, visit| {
            let mut most = |ts: &[Ty]| ts.iter().map(&mut *visit).max().unwrap_or(Holds::Nothing);
            match t {
                Ty::Raw(_) => Holds::Storage,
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
                Ty::Mut(t) | Ty::Lends(t) => visit(t),
                Ty::Struct(..) => most(&self.parts(t)),
                // A declared fn captures nothing.
                Ty::Clo(c) => match (&**c, self.closure(t).and_then(|k| self.facts(&k))) {
                    (CloRef::Item(_), _) => Holds::Nothing,
                    (CloRef::Lambda(..), Some(f)) => match (most(&f.captures), f.moving) {
                        (Holds::Storage, false) => Holds::Address,
                        (h, _) => h,
                    },
                    (CloRef::Lambda(..), None) => Holds::Storage,
                },
                // A fn value is plain (R1); what it lends are its captures, walked where it is made.
                Ty::Fn(..) => Holds::Nothing,
                Ty::Param(k) if self.copy.borrow().contains(k) => Holds::Nothing,
                // A type parameter is a heap value in its generic body (R05.2.4).
                Ty::Param(_) | Ty::Walked(..) => Holds::Storage,
                Ty::Error(cpl_ty::ty::Cause::Said(_)) => error,
                Ty::Ref(_) | Ty::Lent(_) | Ty::Var(_) | Ty::Error(_) | Ty::Hole => Holds::Address,
            }
        })
    }
}

impl Bodies<'_> {
    pub(crate) fn get(&self, i: usize) -> Option<&Func<Ty>> {
        self.funcs.get(i).copied()
    }
    pub(crate) fn main(&self) -> usize {
        self.main
    }
    pub(crate) fn global(&self, g: usize) -> Option<&Ty> {
        self.globals.get(g)
    }
    pub(crate) fn plain(&self, t: &Ty) -> bool {
        self.holds(t) == Holds::Nothing
    }
    /// The declared fn body `i` is written in, whose parameters its types name: a lambda's
    /// is the fn it is written in.
    fn owner(&self, i: usize) -> Option<FnId> {
        match &self.funcs.get(i)?.key {
            FuncKey::Lambda(id) => match id.owner {
                cpl_ty::ty::BodyOf::Fn(f) => Some(f),
                cpl_ty::ty::BodyOf::Top(_) | cpl_ty::ty::BodyOf::Const(_) => None,
            },
            k => k.decl(),
        }
    }
    pub(crate) fn enter(&self, i: usize) {
        let f = self.owner(i);
        let mut copy = f.map(|f| self.d.copy_params(f)).unwrap_or_default();
        // A local typed `[V]T` anywhere in the fn makes `V` a domain, as the checker requires
        // (R04.3): in body `i` or in another body of the same fn.
        for (j, g) in self.funcs.iter().enumerate() {
            if j == i || (f.is_some() && self.owner(j) == f) {
                g.locals
                    .iter()
                    .for_each(|t| self.d.domains_in(t, &mut copy));
            }
        }
        *self.copy.borrow_mut() = copy;
    }
    pub(crate) fn stores(&self, t: &Ty) -> bool {
        self.holds(t) == Holds::Storage
    }
    pub(crate) fn parts(&self, t: &Ty) -> Vec<Ty> {
        let Ty::Struct(s, tys, sets) = t else {
            return vec![];
        };
        let at = Subst { tys, sets };
        let mut out: Vec<Ty> = (self.d.fields(*s).iter()).map(|(_, t)| at.ty(t)).collect();
        let payload = |p| Ty::Struct(p, tys.clone(), Vec::new());
        out.extend(self.d.payloads(*s).into_iter().map(payload));
        out
    }
    /// The declared fn a call names directly.
    pub(crate) fn direct(&self, t: &Target<Ty>) -> Option<FuncKey> {
        match t {
            Target::Fn(r) => Some(FuncKey::Decl(r.decl)),
            Target::Trait { .. } | Target::Case | Target::Inst(_) | Target::Value(_) => None,
        }
    }
    pub(crate) fn named(&self, n: &cpl_ir::whole::Named) -> Option<usize> {
        let cpl_ir::whole::Named::Top(t) = n else {
            return None;
        };
        self.rows.iter().position(|r| r.binds == Some(*t))
    }
    /// Body `k`'s place among these bodies, when it is one of them.
    pub(crate) fn local(&self, k: &FuncKey) -> Option<usize> {
        self.index.get(k).copied()
    }
    /// The body a closure type runs.
    pub(crate) fn closure(&self, t: &Ty) -> Option<FuncKey> {
        let Ty::Clo(c) = t else { return None };
        Some(Self::closure_key(c))
    }
    fn closure_key(c: &CloRef) -> FuncKey {
        match c {
            CloRef::Item(r) => FuncKey::Decl(r.decl),
            CloRef::Lambda(id, ..) => FuncKey::Lambda(*id),
        }
    }
}
