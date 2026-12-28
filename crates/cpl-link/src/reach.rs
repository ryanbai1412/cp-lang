//! What link reaches beyond the program's own lowering, each body answered by its key.

use cpl_base::ids::SourceId;
use cpl_ir::ir::{Arg, Func, FuncKey, GlobalDecl};
use cpl_ir::prog::{CTy, InstKey};
use cpl_ir::whole::Dom;
use cpl_ty::order::{Keys, Ordered};
use cpl_ty::ty::{DomId, FnId, SetAdds, SetTy, StructId, Ty};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// One body group as link reaches it: its fns, each marked lent where it lends (the body
/// and the lambdas it makes), the domains it declares, lowered, and what it gives sets.
#[derive(Clone, Debug, Default)]
pub struct Reached {
    pub funcs: Vec<Func<Ty>>,
    pub domains: Vec<(DomId, Dom)>,
    pub adds: SetAdds,
    /// The top level's globals, by `GlobalId`: each one's type and its binding's facts. Empty
    /// for any other body, whose locals are its fn's.
    pub globals: Vec<GlobalDecl<Ty>>,
}

/// The bodies link reaches beyond the program's own lowering, each one answer by its key
/// that link asks for once. Nothing is said or kept here: what a reached body says is its
/// answer's, read by the key link returns it under ([`Reach`]).
pub trait Reachable {
    /// Where link's events go: nowhere unless the driver logs (signals.md 4.2).
    fn log(&self) -> cpl_base::log::Log<'_> {
        cpl_base::log::Log::OFF
    }
    /// The body `k` names: a declared fn, a context copy or a library const.
    fn body(&self, k: &FuncKey) -> Option<Arc<Reached>>;
    /// The instance of `g`, a fn walking a type parameter's fields (R08.2.13), at `targs`,
    /// whichever calls reach it: its copy and that copy's body, or `None` where `g` is not
    /// checked per instance.
    fn instance(&self, g: FnId, targs: &[Ty]) -> Option<(u64, Arc<Reached>)>;
    /// The copy of impl fn `g` that a trait fn's context `copy` runs (R09.1.3), or `None`
    /// where `g` runs as declared.
    fn impl_copy(&self, copy: &FuncKey, g: FnId) -> Option<FuncKey>;
    /// The key context copy `k` runs as once its `uses checks` setting keeps only the checks
    /// its body can reach (R09.1.3): `Decl` where it then runs as declared.
    fn masked(&self, k: &FuncKey) -> FuncKey {
        k.clone()
    }
    /// The copy of `g` whose read params' written types take the lent marks `shapes` gives
    /// them (ownership.md 3b.1): its number and body, or `None` where `g` runs as declared.
    fn lent_copy(&self, g: FnId, shapes: &[Option<Ty>]) -> Option<(u64, Arc<Reached>)>;
}

/// What link reached beyond the program's own lowering, in the order it first asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reach {
    Body(FuncKey),
    Instance(FnId, Vec<Ty>, Via),
}

impl Ordered for Reach {
    fn cmp_in<K: Keys + ?Sized>(&self, o: &Self, k: &K) -> std::cmp::Ordering {
        match (self, o) {
            (Reach::Body(a), Reach::Body(b)) => a.cmp_in(b, k),
            (Reach::Body(_), Reach::Instance(..)) => std::cmp::Ordering::Less,
            (Reach::Instance(..), Reach::Body(_)) => std::cmp::Ordering::Greater,
            (Reach::Instance(f, ts, via), Reach::Instance(g, us, wia)) => (f.cmp_in(g, k))
                .then_with(|| ts.cmp_in(us, k))
                .then_with(|| via.through.cmp_in(&wia.through, k))
                .then_with(|| via.at.cmp(&wia.at)),
        }
    }
}

/// Where link first reached an instance from: the call that chose its type arguments (the
/// last call up its callers made in a body with none of its own) and the fns from that
/// call's callee down to the instance's. What the instance's answer says is said there
/// (R08.2.13); link says nothing of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Via {
    pub at: Option<SourceId>,
    pub through: Vec<FnId>,
}

/// No body beyond the program's own lowering.
pub struct NoBodies;

impl Reachable for NoBodies {
    fn body(&self, _: &FuncKey) -> Option<Arc<Reached>> {
        None
    }
    fn instance(&self, _: FnId, _: &[Ty]) -> Option<(u64, Arc<Reached>)> {
        None
    }
    fn impl_copy(&self, _: &FuncKey, _: FnId) -> Option<FuncKey> {
        None
    }
    fn lent_copy(&self, _: FnId, _: &[Option<Ty>]) -> Option<(u64, Arc<Reached>)> {
        None
    }
}

/// `a`'s adds joined into `all`: a closed set takes the members of each that reaches it.
pub fn join_adds(all: &mut SetAdds, a: &SetAdds) {
    fn join<K: std::hash::Hash + Eq + Clone>(all: &mut HashMap<K, SetTy>, k: &K, s: &SetTy) {
        match (all.get_mut(k), s) {
            (Some(SetTy::Closed(ms)), SetTy::Closed(more)) => ms.extend(more.iter().cloned()),
            (Some(_), _) => {}
            (None, _) => {
                all.insert(k.clone(), s.clone());
            }
        }
    }
    a.params
        .iter()
        .for_each(|(k, s)| join(&mut all.params, k, s));
    a.globals
        .iter()
        .for_each(|(k, s)| join(&mut all.globals, k, s));
    all.calls
        .extend(a.calls.iter().map(|(k, c)| (*k, c.clone())));
}

impl crate::Linker<'_> {
    /// The key of `g`'s copy whose read params take the lent marks `shapes` gives them
    /// (ownership.md 3b.1); `Decl(g)` where it runs as declared.
    pub(crate) fn lent_key(&mut self, g: FnId, shapes: &[Option<Ty>]) -> FuncKey {
        let Some((c, r)) = self.v.bodies.lent_copy(g, shapes) else {
            return FuncKey::Decl(g);
        };
        let k = FuncKey::Lent(g, c);
        if self.cache.taken.ask(&k) {
            self.cache.taken.take(&self.v, &k, &r);
        }
        k
    }
    /// An instance of a fn walking a type parameter's fields is the copy the checker checked
    /// at its type arguments (R08.2.13).
    pub(crate) fn per_instance(&mut self, k: InstKey) -> InstKey {
        let FuncKey::Decl(g) = k.func else {
            return k;
        };
        if self.body(&k.func).is_none() {
            return k;
        }
        let Some(targs) = k.targs.iter().map(CTy::to_ty).collect::<Option<Vec<_>>>() else {
            return k;
        };
        let ask = (g, targs);
        (self.table.asks).push((ask.clone(), self.making.cur, self.making.site.clone()));
        let c = match self.copies.asked.get(&ask) {
            Some(c) => *c,
            None => {
                if let Some(by) = self.copies.made_by.get(&self.making.key) {
                    self.copies.asker.insert(ask.clone(), by.clone());
                }
                // A copy keeps its first asker; a repeat up the askers ends the chain.
                let mut chain = Vec::new();
                let mut up = self.copies.asker.get(&ask);
                while let Some(d) = up.filter(|d| !chain.contains(*d)) {
                    chain.push(d.clone());
                    up = self.copies.asker.get(d);
                }
                chain.reverse();
                if self.grows(g, &ask.1, &chain) {
                    self.copies.asked.insert(ask, None);
                    return k;
                }
                let reach = Reach::Instance(g, ask.1.clone(), Via::default());
                self.cache.taken.reached.push(reach);
                let made = self.v.bodies.instance(g, &ask.1);
                let log = self.v.bodies.log();
                let log = log.at(self.v.decls.fn_name(g));
                let copy = made.as_ref().map(|(c, _)| *c);
                cpl_base::ev!(
                    log,
                    Link,
                    Debug,
                    "instance.copy",
                    targs = self.v.decls.shown(&ask.1),
                    copied = copy.is_some()
                );
                let c = made.map(|(c, r)| {
                    self.cache.taken.absorb(&self.v, &r);
                    self.cache.taken.make(&r);
                    (self.copies.made_by.entry(FuncKey::Ctx(g, c))).or_insert_with(|| ask.clone());
                    c
                });
                self.copies.asked.insert(ask, c);
                c
            }
        };
        match c {
            Some(c) => InstKey {
                func: FuncKey::Ctx(g, c),
                ..k
            },
            None => k,
        }
    }
    /// Whether `g` at `targs`, asked along `chain`, is an instance reached again through walks
    /// at type arguments holding its own, which grow without end (R08.2.13); link says so once.
    pub(crate) fn grows(&mut self, g: FnId, targs: &[Ty], chain: &[(FnId, Vec<Ty>)]) -> bool {
        let at = chain
            .iter()
            .rposition(|(h, t0)| *h == g && cpl_ty::ty::grew(targs, t0));
        let Some(from) = at else {
            return false;
        };
        let d = self.v.decls;
        let mut names: Vec<String> = (chain[from..].iter())
            .map(|(h, _)| d.fn_name(*h).to_string())
            .collect();
        names.dedup();
        let grew = cpl_ir::prog::Growth::Walk { names, at: g };
        if !self.growth.contains(&grew) {
            self.growth.push(grew);
        }
        true
    }
}

impl crate::Linker<'_> {
    /// `targs`, a call to fn `g`'s, with the lent marks its `args` carry as linked. A per-instance
    /// copy's checker solves its calls' type arguments at its lent-free key, while a value read
    /// off its parameters keeps the marks its instance has (R08.2.13): `Mapped<lent List>` given
    /// where the copy solved `Mapped<List>` makes the callee's `S` a `lent List`.
    pub(crate) fn take_arg_marks(&self, g: FnId, args: &[Arg<CTy>], targs: &mut [CTy]) {
        let was = targs.to_vec();
        let held = |d| crate::held_params(self.v.decls, self.v.structs, d);
        for (decl, a) in self.v.decls.param_tys(g).iter().zip(args) {
            let given = match a {
                Arg::Value(e) => Some(e.ty.clone()),
                Arg::View(p) | Arg::Lend(p) => self.place_ty(p),
            };
            if let Some(t) = given {
                take_marks(decl, &t, targs, &held, true);
            }
        }
        if was != targs {
            let log = self.v.bodies.log();
            let log = log.at(self.v.decls.fn_name(g));
            cpl_base::ev!(
                log,
                Link,
                Debug,
                "call.marks",
                was = format!("{was:?}"),
                now = format!("{targs:?}")
            );
        }
    }
}

/// Binds each type parameter of `decl`, a parameter's written type, to `arg`, the argument's
/// linked type, where its type argument differs from it in lent marks alone. `top` when `arg`
/// is the whole argument, whose own mark is the slot's: the type argument's is kept. A struct's
/// type argument says its marks only where `held` says a field holds it: `Version<S>` keeps no
/// `S`, so its linked `S` is lent-free whatever the callee's is.
fn take_marks(
    decl: &Ty,
    arg: &CTy,
    targs: &mut [CTy],
    held: &dyn Fn(StructId) -> BTreeSet<usize>,
    top: bool,
) {
    if let Ty::Param(k) = decl {
        if let Some(t) = targs.get_mut(*k) {
            if arg != t && unmarked(arg) == unmarked(t) {
                *t = match (top, &*t) {
                    (true, CTy::Lent(_)) => CTy::Lent(Box::new(arg.unlent().clone())),
                    (true, _) => arg.unlent().clone(),
                    (false, _) => arg.clone(),
                };
            }
        }
    } else if let Ty::Lent(d) = decl {
        take_marks(d, arg, targs, held, top);
    } else if let (true, CTy::Lent(a)) = (top, arg) {
        take_marks(decl, a, targs, held, false);
    } else if let (Ty::Struct(d, ts, _), CTy::Struct(e, us, _)) = (decl, arg) {
        if d == e && ts.len() == us.len() {
            let kept = held(*d);
            for (i, (t, u)) in ts.iter().zip(us).enumerate() {
                if kept.contains(&i) {
                    take_marks(t, u, targs, held, false);
                }
            }
        }
    }
}

/// `t` with every lent mark dropped.
fn unmarked(t: &CTy) -> CTy {
    match t {
        CTy::Lent(e) => unmarked(e),
        CTy::Struct(d, ts, ss) => CTy::Struct(*d, ts.iter().map(unmarked).collect(), ss.clone()),
        t => t.clone(),
    }
}
