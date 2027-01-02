//! What link reaches beyond the program's own lowering, each body answered by its key.

use cpl_ir::ir::{Arg, Func, FuncKey, GlobalDecl};
use cpl_ir::prog::CTy;
use cpl_ir::whole::Dom;
use cpl_ty::ty::{DomId, FnId, FnRef, SetAdds, SetTy, StructId, Ty};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// One body group as link reaches it: its fns, each marked lent where it lends (the body
/// and the lambdas it makes), the domains it declares, lowered, and what it gives sets.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reached {
    pub funcs: Vec<Func<Ty>>,
    pub domains: Vec<(DomId, Dom)>,
    pub adds: SetAdds,
    /// The top level's globals, by `GlobalId`: each one's type and its binding's facts. Empty
    /// for any other body, whose locals are its fn's.
    pub globals: Vec<GlobalDecl<Ty>>,
}

impl cpl_base::show::Show for Reached {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("funcs", self.funcs.len());
        out.count("domains", self.domains.len());
    }
}

/// The bodies link reaches beyond the program's own lowering, each one answer by its key
/// that link asks for once. Nothing is said or kept here: what a reached body says is its
/// answer's, read by the key link returns it under.
pub trait Reachable {
    /// Where link's events go: nowhere unless the driver logs (signals.md 4.2).
    fn log(&self) -> cpl_base::log::Log<'_> {
        cpl_base::log::Log::OFF
    }
    /// The body `k` names: a declared fn, a context copy or a library const.
    fn body(&self, k: &FuncKey) -> Option<Arc<Reached>>;
    /// Whether this home lacks `k`'s body, which only a job's top level gives: what is made
    /// reading it is then the job's to make (`Made::reads_job`).
    fn lacks(&self, _k: &FuncKey) -> bool {
        false
    }
    /// The top level the globals are numbered in: none where the instances made need none.
    fn top(&self) -> Arc<Reached> {
        self.body(&FuncKey::Main).unwrap_or_default()
    }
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
    /// Instance `key` as its key alone makes it, its `instance` answer (`instance::instance`).
    fn instance(&self, key: &cpl_ir::prog::InstKey) -> Arc<crate::Made>;
    /// The body with its hidden size parameters, still in its own numbering.
    fn threaded(
        &self,
        key: &cpl_ir::prog::InstKey,
        trace: Option<&Arc<crate::Trace>>,
    ) -> Result<Arc<crate::Threaded>, Box<cpl_base::msg::Msg>>;
    /// `at`'s closure sets as its `grown` answer settles them (`sets::grow`).
    fn grown(&self, at: &crate::Pend) -> crate::Grown;
}

/// `a`'s adds joined into `all`: a closed set takes the members of each that reaches it.
pub fn join_adds(all: &mut SetAdds, a: &SetAdds) {
    fn join<K: Ord + Clone>(all: &mut BTreeMap<K, SetTy>, k: &K, s: &SetTy) {
        all.entry(k.clone())
            .and_modify(|set| set.join(s))
            .or_insert_with(|| s.clone());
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
}

impl crate::Linker<'_> {
    /// `targs`, a call to fn `g`'s, with the lent marks its `args` carry as linked. The checker
    /// solves a call's type arguments lent-free, while a value read off a generic body's
    /// parameters keeps the marks its instance has: `Mapped<lent List>` given where the body
    /// solved `Mapped<List>` makes the callee's `S` a `lent List`.
    pub(crate) fn take_arg_marks(&self, f: &FnRef, args: &[Arg<CTy>], targs: &mut [CTy]) {
        let g = f.decl;
        let was = targs.to_vec();
        let held = |d| crate::held_params(self.v.decls, self.v.structs, d);
        for (i, (decl, a)) in self.v.decls.param_tys(g).iter().zip(args).enumerate() {
            let decl = FnRef::param_layout(&f.lent, i, decl);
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
        take_marks(d, arg.unlent(), targs, held, top);
    } else if let (true, CTy::Lent(a)) = (top, arg) {
        take_marks(decl, a, targs, held, false);
    } else if let (Ty::Struct(d, ts, _), CTy::Struct(e, us, _)) = (decl, arg) {
        // The shaped parameter can also carry concrete field layouts.
        // Only the declared prefix binds type arguments.
        if d == e && ts.len() >= us.len() {
            let kept = held(*d);
            for (i, (t, u)) in ts.iter().zip(us.iter()).enumerate() {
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
        CTy::Struct(d, ts, ss) => CTy::Struct(
            *d,
            cpl_ir::prog::StructArgs::new(ts.iter().map(unmarked).collect(), ts.len()),
            ss.clone(),
        ),
        t => t.clone(),
    }
}
