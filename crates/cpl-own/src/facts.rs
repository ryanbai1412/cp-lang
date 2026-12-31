//! What one body tells the bodies that call it or hold it as a value (ownership.md §2,
//! core-plan W6). Facts are computed from their item's bodies alone, and a body is checked
//! reading only these facts of every other body, so an edit inside one body recomputes only
//! its own item's facts.
use crate::generic::Bodies;
use cpl_ir::ir::{FuncKey, EK};
use cpl_ty::ty::{FnId, SetTy, Ty};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// What one body tells its readers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BodyFacts {
    /// Its name, for the log.
    pub(crate) name: String,
    /// What running it touches outside it (R05.10.3, R10).
    pub(crate) reach: crate::check::Reach,
    /// Its captures' types, and whether it owns them: what a value of it holds.
    pub(crate) captures: Vec<Ty>,
    pub(crate) moving: bool,
    /// Whether it takes a fn among its parameters, so a call may hand it another closure.
    pub(crate) takes_fn: bool,
    /// Whether it is a generator that yields closures over its own `var`s (R05.10.2).
    pub(crate) yields_refs: bool,
    /// The declared generators its `for`s walk.
    pub(crate) walks: BTreeSet<FnId>,
    /// The globals it names, and those its walks lend their generators: what a call of it
    /// borrows when its result does (R05.10.18), and what a value of it holds when not (R05.7.3).
    pub(crate) names: BTreeSet<usize>,
    pub(crate) walked: BTreeSet<usize>,
}

/// One item's facts: each of its bodies', and the fn values it puts in globals' sets.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ItemFacts {
    bodies: BTreeMap<FuncKey, Arc<BodyFacts>>,
    feeds: BTreeMap<(usize, usize), Vec<Ty>>,
}

impl ItemFacts {
    /// Body `k`'s facts, when it is one of the item's bodies.
    pub fn body(&self, k: &FuncKey) -> Option<Arc<BodyFacts>> {
        self.bodies.get(k).cloned()
    }
    /// The types of the fn values the item puts in each global's sets, by (global, set).
    pub fn feeds(&self) -> &BTreeMap<(usize, usize), Vec<Ty>> {
        &self.feeds
    }
}

impl cpl_base::show::Show for ItemFacts {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("bodies", self.bodies.len());
        out.count("feeds", self.feeds.len());
    }
}

/// How a check reads every body outside the item it checks: the driver's answers.
pub trait Facts {
    /// Body `k`'s facts, as its item's answer says; `None` for a body of no item of the scope.
    fn body(&self, k: &FuncKey) -> Option<Arc<BodyFacts>>;
    /// Whether calling lambda `k`'s fn value returns a value borrowing what it uses (R05.10.18).
    fn lent_result(&self, k: &FuncKey) -> bool;
    /// The types of the fn values the scope's bodies put in global `g`'s `k`-th set (R05.10.17).
    fn fed(&self, g: usize, k: usize) -> Vec<Ty>;
}

/// No other body: what an item's own facts are computed against, since they read none.
pub(crate) struct Alone;

impl Facts for Alone {
    fn body(&self, _: &FuncKey) -> Option<Arc<BodyFacts>> {
        None
    }
    fn lent_result(&self, _: &FuncKey) -> bool {
        false
    }
    fn fed(&self, _: usize, _: usize) -> Vec<Ty> {
        Vec::new()
    }
}

/// The facts of the item whose bodies `b` holds.
pub(crate) fn item(b: &Bodies) -> ItemFacts {
    let mut out = ItemFacts::default();
    for (i, f) in b.funcs.iter().enumerate() {
        if out.bodies.contains_key(&f.key) {
            continue;
        }
        out.bodies.insert(f.key.clone(), Arc::new(body(b, i)));
        cpl_ir::ir::visit_exprs(f, &mut |e| {
            if let (EK::Inject(x) | EK::Widen(x), Ty::Fn(_, _, SetTy::Global(g, k))) =
                (&e.kind, &e.ty)
            {
                out.feeds.entry((*g, *k)).or_default().push(x.ty.clone());
            }
        });
    }
    out
}

fn body(b: &Bodies, i: usize) -> BodyFacts {
    let f = b.funcs[i];
    let (names, walked) = crate::check::globals_named(b, i);
    BodyFacts {
        name: f.name.to_string(),
        reach: crate::check::reach(b, i),
        captures: (f.params[..f.n_captures].iter())
            .map(|(l, _)| f.locals[*l].clone())
            .collect(),
        moving: f.moving,
        takes_fn: crate::check::takes_fn(f),
        yields_refs: crate::escape::yields_refs(b, f),
        walks: crate::escape::walked_fns(f),
        names,
        walked,
    }
}
