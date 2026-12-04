//! What link reaches beyond the program's own lowering, each body answered by its key.

use cpl_base::ids::SourceId;
use cpl_ir::ir::{Func, FuncKey, GlobalDecl};
use cpl_ir::prog::{CTy, InstKey};
use cpl_ir::whole::Dom;
use cpl_ty::order::{Keys, Ordered};
use cpl_ty::ty::{DomId, FnId, SetAdds, SetTy, Ty};
use std::collections::HashMap;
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

impl crate::Link<'_> {
    /// The key of `g`'s copy whose read params take the lent marks `shapes` gives them
    /// (ownership.md 3b.1); `Decl(g)` where it runs as declared.
    pub(crate) fn lent_key(&self, g: FnId, shapes: &[Option<Ty>]) -> FuncKey {
        let Some((c, r)) = self.bodies.lent_copy(g, shapes) else {
            return FuncKey::Decl(g);
        };
        let k = FuncKey::Lent(g, c);
        if self.asked_bodies.borrow_mut().insert(k.clone()) {
            self.take(&k, &r);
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
        let ask = (g, k.targs.iter().map(CTy::to_ty).collect::<Vec<_>>());
        (self.asks).push((ask.clone(), self.cur, self.site.clone()));
        let c = match self.asked.get(&ask) {
            Some(c) => *c,
            None => {
                if let Some(by) = self.made_by.get(&self.linking) {
                    self.asker.insert(ask.clone(), by.clone());
                }
                // A copy keeps its first asker; a repeat up the askers ends the chain.
                let mut chain = Vec::new();
                let mut up = self.asker.get(&ask);
                while let Some(d) = up.filter(|d| !chain.contains(*d)) {
                    chain.push(d.clone());
                    up = self.asker.get(d);
                }
                chain.reverse();
                if self.grows(g, &ask.1, &chain) {
                    self.asked.insert(ask, None);
                    return k;
                }
                let reach = Reach::Instance(g, ask.1.clone(), Via::default());
                self.reached.borrow_mut().push(reach);
                let made = self.bodies.instance(g, &ask.1);
                let log = self.bodies.log();
                let log = log.at(self.d.fn_name(g));
                let copy = made.as_ref().map(|(c, _)| *c);
                cpl_base::ev!(
                    log,
                    Link,
                    Debug,
                    "instance.copy",
                    targs = self.d.shown(&ask.1),
                    copied = copy.is_some()
                );
                let c = made.map(|(c, r)| {
                    self.absorb(&r);
                    let mut made = self.made.borrow_mut();
                    for f in &r.funcs {
                        made.insert(f.key.clone(), std::rc::Rc::new(f.clone()));
                    }
                    (self.made_by.entry(FuncKey::Ctx(g, c))).or_insert_with(|| ask.clone());
                    c
                });
                self.asked.insert(ask, c);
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
        let d = self.d;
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
