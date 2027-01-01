//! Ownership of a scope's bodies, an item at a time (core-plan W6): an item is a fn's bodies,
//! or the program's top level's. `own_facts(g)` says what item `g`'s bodies tell the bodies
//! that call them or hold them as values, read from those bodies alone; `own_group(g)` checks
//! them reading every other body only through its facts; `own_check` puts every item's errors
//! in one order. So an edit inside one body computes its own item's facts and check again,
//! and another item's check only if the facts it reads changed.
use super::*;
use crate::answered::{answered, answered_or};
use crate::answered_alone;
use cpl_ir::ir::FuncKey;
use cpl_ty::ty::{AddedId, BodyOf, FnId, FnRef, SetTy, Ty};
use std::collections::{BTreeMap, BTreeSet};

/// An item of a scope, under a build: fn `g`'s bodies, or (`None`) the top level's.
type ItemKey = (Scope, Build, bool, Option<FnId>);

/// `own_check(scope, build, tops)`: the ownership errors of each body of `scope`, by fn (`None`:
/// the top level), each body checked once before link (R7).
pub struct OwnCheck;
#[derive(Clone, PartialEq, Eq)]
pub struct OwnErrors {
    pub errors: std::collections::BTreeMap<Option<cpl_ty::ty::FnId>, Vec<cpl_items::diag::Msg>>,
}
impl Query for OwnCheck {
    type Key = (Scope, Build, bool);
    type Value = Shared<OwnErrors>;
    const NAME: &'static str = "own_check";
    const STAGE: Topic = Topic::Own;
    fn compute(
        db: &Computing<Self>,
        (scope, build, tops): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        let d = declared(db, scope)?;
        let view = crate::inputs::OwnView(&*d);
        let items = db.get::<OwnItems>(scope)?;
        let item = |g: &Option<FnId>| (scope.clone(), build.clone(), *tops, *g);
        // Each body's item: the first that holds it.
        let mut owner = BTreeMap::new();
        for g in items.0.iter() {
            for k in db.get::<GroupKeys>(&item(g))?.0.iter() {
                owner.entry(k.clone()).or_insert(*g);
            }
        }
        let mut said = Vec::new();
        for g in items.0.iter() {
            let got = db.get::<OwnGroup>(&item(g))?;
            let mine = |k: &FuncKey| owner.get(k) == Some(g);
            said.extend((got.0.iter()).filter(|(_, k, _)| mine(k)).cloned());
        }
        cpl_own::in_order(&view, &mut said);
        for (_, k, m) in &said {
            let log = db.log();
            cpl_base::ev!(
                log,
                Own,
                Debug,
                "lend.error",
                body = db.shown(k).text(),
                code = m.code.0,
                text = &m.text
            );
        }
        let mut errors: BTreeMap<_, Vec<_>> = Default::default();
        for (_, k, m) in said {
            errors
                .entry(owner.get(&k).copied().flatten())
                .or_default()
                .push(m);
        }
        Ok(Shared(Arc::new(OwnErrors { errors })))
    }
}

/// `own_group(scope, build, tops, g)`: the ownership errors of item `g`'s bodies, each with its
/// pass ([`cpl_own::check`]), reading every other body through its item's `own_facts`.
pub struct OwnGroup;
impl Query for OwnGroup {
    type Key = ItemKey;
    type Value = GroupErrors;
    const NAME: &'static str = "own_group";
    const STAGE: Topic = Topic::Own;
    fn compute(db: &Computing<Self>, key: &Self::Key) -> Result<Self::Value, DbError> {
        let d = declared(db, &key.0)?;
        let group = db.get::<GroupFuncs>(key)?;
        let facts = DbFacts::new(db, key)?;
        let view = crate::inputs::OwnView(&*d);
        let funcs = group.0.funcs.iter().collect();
        let said = cpl_own::check(&view, db.log(), funcs, &group.0.globals, &facts);
        Ok(GroupErrors(Arc::new(said)))
    }
}

/// `own_facts(scope, build, tops, g)`: what item `g`'s bodies tell the bodies that call them
/// or hold them as values ([`cpl_own::ItemFacts`]), read from its bodies alone.
pub struct OwnFacts;
impl Query for OwnFacts {
    type Key = ItemKey;
    type Value = Shared<cpl_own::ItemFacts>;
    const NAME: &'static str = "own_facts";
    const STAGE: Topic = Topic::Own;
    fn compute(db: &Computing<Self>, key: &Self::Key) -> Result<Self::Value, DbError> {
        let d = declared(db, &key.0)?;
        let group = db.get::<GroupFuncs>(key)?;
        let view = crate::inputs::OwnView(&*d);
        let funcs = group.0.funcs.iter().collect();
        let facts = cpl_own::facts(&view, db.log(), funcs, &group.0.globals);
        Ok(Shared(Arc::new(facts)))
    }
}

/// `lent_result(scope, build, tops, k)`: whether calling lambda `k`'s fn value returns a value
/// borrowing what it uses (R05.10.18). Lambdas that call each other's values settle as the
/// least fixpoint from none lending.
pub struct LentResult;
impl Query for LentResult {
    type Key = (Scope, Build, bool, FuncKey);
    type Value = bool;
    const NAME: &'static str = "lent_result";
    const STAGE: Topic = Topic::Own;
    fn compute(
        db: &Computing<Self>,
        (scope, build, tops, k): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        let facts = DbFacts::new(db, &(scope.clone(), build.clone(), *tops, None))?;
        let Some(item) = facts.item(k) else {
            return Ok(false);
        };
        let d = declared(db, scope)?;
        let group = db.get::<GroupFuncs>(&item)?;
        let view = crate::inputs::OwnView(&*d);
        let funcs = group.0.funcs.iter().collect();
        let globals = &group.0.globals;
        Ok(cpl_own::lent_result(
            &view,
            db.log(),
            funcs,
            globals,
            &facts,
            k,
        ))
    }
    fn bottom(_: &Self::Key) -> Option<Self::Value> {
        Some(false)
    }
}

/// Only the call edges and set contributions of this item. Editing arithmetic
/// in a callback factory should not recheck each body using its result.
pub struct SetSummary;
impl Query for SetSummary {
    type Key = ItemKey;
    type Value = Shared<Contributions>;
    const NAME: &'static str = "set_summary";
    const STAGE: Topic = Topic::Own;
    fn compute(
        db: &Computing<Self>,
        (scope, build, tops, g): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        let mut summary = Contributions::default();
        contributions(db, scope, build, *tops, *g, |adds| {
            summary.calls.clone_from(&adds.calls);
            summary.params.clone_from(&adds.params);
        })?;
        Ok(Shared(Arc::new(summary)))
    }
}

#[derive(Default, PartialEq, Eq)]
pub struct Contributions {
    calls: BTreeMap<AddedId, (FnRef, usize)>,
    params: BTreeMap<(FnId, usize), SetTy>,
}

impl cpl_base::show::Show for Contributions {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("calls", self.calls.len());
        out.count("slots", self.params.len());
    }
}

type SlotKey = (usize, usize);
type ScopeKey = (Scope, Build, bool);

/// Index only the writers, in declaration order. Changing what one writes
/// leaves this answer equal and invalidates only the slots it feeds.
struct GlobalWriters;
impl Query for GlobalWriters {
    type Key = ScopeKey;
    type Value = Shared<Writers>;
    const NAME: &'static str = "global_writers";
    const STAGE: Topic = Topic::Own;
    fn compute(db: &Computing<Self>, key: &Self::Key) -> Result<Self::Value, DbError> {
        let mut writers = Writers::default();
        for &g in db.get::<OwnItems>(&key.0)?.0.iter() {
            contributions(db, &key.0, &key.1, key.2, g, |adds| {
                for &slot in adds.globals.keys() {
                    writers.by_slot.entry(slot).or_default().push(g);
                }
            })?;
        }
        Ok(Shared(Arc::new(writers)))
    }
}

#[derive(Default, PartialEq, Eq)]
struct Writers {
    by_slot: BTreeMap<SlotKey, Vec<Option<FnId>>>,
}
impl cpl_base::show::Show for Writers {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("slots", self.by_slot.len());
    }
}

/// Link takes every global slot, including writes from bodies it may not reach.
pub struct GlobalSets;
impl Query for GlobalSets {
    type Key = ScopeKey;
    type Value = Shared<Sets>;
    const NAME: &'static str = "global_sets";
    const STAGE: Topic = Topic::Own;
    fn compute(db: &Computing<Self>, key: &Self::Key) -> Result<Self::Value, DbError> {
        let writers = db.get::<GlobalWriters>(key)?;
        let mut sets = BTreeMap::new();
        for &slot in writers.0.by_slot.keys() {
            if let Some(value) = db.get::<GlobalSet>(&(key.clone(), slot))? {
                sets.insert(slot, value.0);
            }
        }
        Ok(Shared(Arc::new(Sets(sets))))
    }
}

/// Ownership needs only the set of callbacks reaching this slot (R05.10.17).
struct GlobalSet;
impl Query for GlobalSet {
    type Key = (ScopeKey, SlotKey);
    type Value = Option<Slot>;
    const NAME: &'static str = "global_set";
    const STAGE: Topic = Topic::Own;
    fn compute(db: &Computing<Self>, (key, slot): &Self::Key) -> Result<Self::Value, DbError> {
        let writers = db.get::<GlobalWriters>(key)?;
        let Some(items) = writers.0.by_slot.get(slot) else {
            return Ok(None);
        };
        let mut set: Option<SetTy> = None;
        for &g in items {
            contributions(db, &key.0, &key.1, key.2, g, |adds| {
                let value = &adds.globals[slot];
                match &mut set {
                    Some(current) => current.join(value),
                    None => set = Some(value.clone()),
                }
            })?;
        }
        Ok(set.map(Slot))
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Slot(SetTy);
impl cpl_base::show::Show for Slot {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        if let SetTy::Closed(members) = &self.0 {
            out.count("members", members.len());
        }
    }
}

fn contributions(
    db: &Db,
    scope: &Scope,
    build: &Build,
    tops: bool,
    g: Option<FnId>,
    visit: impl FnOnce(&cpl_ty::ty::SetAdds),
) -> Result<(), DbError> {
    let typing = build.typing();
    match (g, scope) {
        (None, Scope::Program(root)) => visit(&db.get::<Top>(&(root.clone(), typing))?.0.adds),
        (Some(f), _) => {
            if let Some(a) = db.get::<Body>(&fn_key(db, scope, &typing, tops, f))? {
                visit(&a.0.adds);
            }
        }
        (None, Scope::Std) => {}
    }
    Ok(())
}

/// Each global's fn-value sets, as [`GlobalSets`] answers them.
#[derive(PartialEq, Eq)]
pub struct Sets(BTreeMap<(usize, usize), cpl_ty::ty::SetTy>);
impl Sets {
    /// What is put in each global's fn-value sets, by (global, set).
    pub(crate) fn puts(&self) -> &BTreeMap<(usize, usize), cpl_ty::ty::SetTy> {
        &self.0
    }
}
impl cpl_base::show::Show for Sets {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("sets", self.0.len());
    }
}

/// `own_items(scope)`: the items of `scope` in declaration order: a program's top level, then
/// each fn said alone; std's fns.
pub struct OwnItems;
impl Query for OwnItems {
    type Key = Scope;
    type Value = Shared<Items>;
    const NAME: &'static str = "own_items";
    const STAGE: Topic = Topic::Own;
    fn compute(db: &Computing<Self>, scope: &Self::Key) -> Result<Self::Value, DbError> {
        let d = declared(db, scope)?;
        let std = db.get::<StdDeclared>(&())?.0;
        let items = match scope {
            Scope::Program(_) => std::iter::once(None)
                .chain(
                    (d.fns.ids())
                        .filter(|g| !std.fns.has(*g) && answered_alone(&*d, *g))
                        .map(Some),
                )
                .collect(),
            Scope::Std => std.fns.ids().map(Some).collect(),
        };
        Ok(Shared(Arc::new(Items(items))))
    }
}

/// A scope's items, as [`OwnItems`] answers them.
#[derive(PartialEq, Eq)]
pub struct Items(BTreeSet<Option<FnId>>);
impl Items {
    fn iter(&self) -> impl Iterator<Item = &Option<FnId>> {
        self.0.iter()
    }
}
impl cpl_base::show::Show for Items {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("items", self.0.len());
    }
}

/// Every body's facts, as the ownership and set answers of one scope and
/// build say.
struct DbFacts<'a> {
    db: &'a Db,
    scope: Scope,
    build: Build,
    tops: bool,
    items: Shared<Items>,
}
impl<'a> DbFacts<'a> {
    fn new(db: &'a Db, (scope, build, tops, _): &ItemKey) -> Result<Self, DbError> {
        Ok(DbFacts {
            db,
            scope: scope.clone(),
            build: build.clone(),
            tops: *tops,
            items: db.get::<OwnItems>(scope)?,
        })
    }
    /// The item body `k` is one of: a lambda's is the item it is written in.
    fn item(&self, k: &FuncKey) -> Option<ItemKey> {
        let g = match k {
            FuncKey::Decl(f) => Some(*f),
            FuncKey::Lambda(id) => match id.owner {
                BodyOf::Fn(f) => Some(f),
                BodyOf::Top(_) => None,
                BodyOf::Const(_) => return None,
            },
            FuncKey::Main | FuncKey::Case => None,
            FuncKey::Ctx(..) | FuncKey::Lent(..) | FuncKey::Const(_) => return None,
        };
        let key = (self.scope.clone(), self.build.clone(), self.tops, g);
        self.items.0 .0.contains(&g).then_some(key)
    }
}
impl cpl_own::Facts for DbFacts<'_> {
    fn body(&self, k: &FuncKey) -> Option<Arc<cpl_own::BodyFacts>> {
        let item = self.item(k)?;
        let got = self.db.get::<OwnFacts>(&item).map(Some);
        answered_or(self.db, got, None)?.0.body(k)
    }
    fn lent_result(&self, k: &FuncKey) -> bool {
        let key = (self.scope.clone(), self.build.clone(), self.tops, k.clone());
        answered(self.db, self.db.get::<LentResult>(&key))
    }
    fn added_set(&self, at: AddedId) -> Option<(FnRef, SetTy)> {
        let read = |g| {
            let key = (self.scope.clone(), self.build.clone(), self.tops, g);
            answered(self.db, self.db.get::<SetSummary>(&key).map(Some))
        };
        let owner = match at.owner {
            BodyOf::Fn(f) => Some(f),
            BodyOf::Top(_) => None,
            BodyOf::Const(_) => return None,
        };
        let summary = read(owner)?;
        let (call, slot) = summary.0.calls.get(&at)?;
        let body = read(Some(call.decl))?;
        let added = body.0.params.get(&(call.decl, *slot))?;
        Some((call.clone(), added.clone()))
    }
    fn global_set(&self, g: usize, k: usize) -> Option<cpl_ty::ty::SetTy> {
        let key = (self.scope.clone(), self.build.typing(), self.tops);
        let got = self.db.get::<GlobalSet>(&(key, (g, k)));
        answered(self.db, got).map(|slot| slot.0)
    }
}

/// `group_keys(scope, build, tops, g)`: the bodies of item `g`, cut off by value, so which
/// item owns a body is read without the bodies.
pub struct GroupKeys;
impl Query for GroupKeys {
    type Key = ItemKey;
    type Value = Shared<Vec<FuncKey>>;
    const NAME: &'static str = "group_keys";
    const STAGE: Topic = Topic::Own;
    fn compute(db: &Computing<Self>, key: &Self::Key) -> Result<Self::Value, DbError> {
        let got = db.get::<GroupFuncs>(key)?;
        Ok(Shared(Arc::new(
            got.0.funcs.iter().map(|f| f.key.clone()).collect(),
        )))
    }
}

/// `group_funcs(scope, build, tops, g)`: item `g`'s bodies, marked, with the globals they are
/// checked against, cut off by value.
pub struct GroupFuncs;
impl Query for GroupFuncs {
    type Key = ItemKey;
    type Value = Shared<Group>;
    const NAME: &'static str = "group_funcs";
    const STAGE: Topic = Topic::Own;
    fn compute(
        db: &Computing<Self>,
        (scope, build, tops, g): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        let (funcs, globals) = group(db, scope, build, *tops, *g)?;
        Ok(Shared(Arc::new(Group { funcs, globals })))
    }
}

/// An item's bodies, as [`GroupFuncs`] answers them.
#[derive(PartialEq)]
pub struct Group {
    funcs: Vec<cpl_ir::ir::Func<Ty>>,
    globals: Vec<cpl_ir::ir::GlobalDecl<Ty>>,
}
impl cpl_base::show::Show for Group {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("bodies", self.funcs.len());
    }
}

/// One item's ownership errors, each with its pass and body.
#[derive(Clone, PartialEq)]
pub struct GroupErrors(pub Arc<Vec<(u8, FuncKey, cpl_items::diag::Msg)>>);
impl Eq for GroupErrors {}
impl cpl_base::show::Show for GroupErrors {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("errors", self.0.len());
    }
}

/// Item `g`'s bodies, marked, and the globals they are checked against.
#[allow(clippy::type_complexity)]
fn group(
    db: &Db,
    scope: &Scope,
    build: &Build,
    tops: bool,
    g: Option<FnId>,
) -> Result<(Vec<cpl_ir::ir::Func<Ty>>, Vec<cpl_ir::ir::GlobalDecl<Ty>>), DbError> {
    let top = match scope {
        Scope::Program(root) => Some(db.get::<MarkedTop>(&(root.clone(), build.clone()))?),
        Scope::Std => None,
    };
    let globals = top.as_ref().map_or_else(Vec::new, |t| t.0.globals.clone());
    let funcs = match (g, &top) {
        (None, Some(t)) => t.0.funcs.clone(),
        (None, None) => Vec::new(),
        (Some(g), _) => {
            let key = (scope.clone(), build.clone(), tops, g);
            with_lowered(db, &key, |view, funcs, lends| {
                crate::own::mark_group(view, funcs.iter().cloned(), &mut [], &[], lends)
            })?
            .unwrap_or_default()
        }
    };
    Ok((funcs, globals))
}
