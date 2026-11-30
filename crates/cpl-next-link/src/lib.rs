//! Contract 5: generic IR -> instances. The link step: it decides which
//! instances exist and what each function-value set holds, from the whole program.
use cpl_next_decls::decls::{Choice, ImplIdx, TraitRef};
use cpl_next_decls::diag::Msg;
use cpl_next_decls::sym::Sym;
use cpl_next_decls::views::{Generics, ImplChoice, Items, Marks, Names, Summaries};
use cpl_next_ir::ir::*;
use cpl_next_ir::ops::{DomainOp, Intrinsic};
use cpl_next_ir::order::Ordered;
use cpl_next_ir::ty::*;
use cpl_next_ir::unbuilt::Unbuilt;
use cpl_next_ir::whole::{Dom, DomValue, GlobalId};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

pub use cpl_next_ir::prog::{parts, CSet, CTy, InstKey, Program};
use origins::number_origins;
use sets::{Added, Frame, Gather, Grown, Read};

mod canon;
mod consts;
mod events;
mod origins;
mod sets;
mod share;
pub use canon::canonicalize;
pub use events::add_events;

/// One body group as link reaches it: its fns, each marked lent where it lends (the body
/// and the lambdas it makes), the domains it declares, lowered, and what it gives sets.
#[derive(Clone, Debug, Default)]
pub struct Reached {
    pub funcs: Vec<Func<Ty>>,
    pub domains: Vec<(DomId, Dom)>,
    pub adds: SetAdds,
}

/// The instances an instance was reached through, outermost first (R08.2.10).
pub type Chain = Vec<(FnId, Vec<Ty>)>;

/// The bodies link reaches beyond the program's own lowering, each one answer by its key
/// that link asks for once. Nothing is said or kept here: what a reached body says is its
/// answer's, read by the key link returns it under ([`Reach`]).
pub trait Bodies {
    /// The body `k` names: a declared fn, a context copy or a library const.
    fn body(&self, k: &FuncKey) -> Option<Arc<Reached>>;
    /// The instance of `g`, a fn walking a type parameter's fields (R08.2.13), at `targs`,
    /// reached through `chain`: its copy and that copy's body, or `None` where `g` is not
    /// checked per instance or its instance grows.
    fn instance(
        &self,
        g: FnId,
        targs: &[Ty],
        chain: &[(FnId, Vec<Ty>)],
    ) -> Option<(u64, Arc<Reached>)>;
    /// The copy of impl fn `g` that a trait fn's context `copy` runs (R09.1.3), or `None`
    /// where `g` runs as declared.
    fn impl_copy(&self, copy: &FuncKey, g: FnId) -> Option<FuncKey>;
}

/// What link reached beyond the program's own lowering, in the order it first asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reach {
    Body(FuncKey),
    Instance(FnId, Vec<Ty>, Chain),
}

/// No body beyond the program's own lowering.
pub struct NoBodies;

impl Bodies for NoBodies {
    fn body(&self, _: &FuncKey) -> Option<Arc<Reached>> {
        None
    }
    fn instance(&self, _: FnId, _: &[Ty], _: &[(FnId, Vec<Ty>)]) -> Option<(u64, Arc<Reached>)> {
        None
    }
    fn impl_copy(&self, _: &FuncKey, _: FnId) -> Option<FuncKey> {
        None
    }
}

/// `a`'s adds joined into `all`: a closed set takes the members of each that reaches it.
fn join_adds(all: &mut SetAdds, a: &SetAdds) {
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

enum Body<'a> {
    Given(&'a Func<Ty>),
    Made(std::rc::Rc<Func<Ty>>),
}

impl std::ops::Deref for Body<'_> {
    type Target = Func<Ty>;
    fn deref(&self) -> &Func<Ty> {
        match self {
            Body::Given(f) => f,
            Body::Made(f) => f,
        }
    }
}

impl<'a> Link<'a> {
    /// The generic IR of `k`, lowered with the program or made when link first asked for it.
    /// A body's domains come with it however it was lowered: by its key, the first time.
    fn body(&self, k: &FuncKey) -> Option<Body<'a>> {
        let given = self.generic.generic(k);
        if self.asked_bodies.borrow_mut().insert(k.clone()) {
            if let Some(r) = self.bodies.body(k) {
                if given.is_none() {
                    let mut made = self.made.borrow_mut();
                    for f in &r.funcs {
                        made.insert(f.key.clone(), std::rc::Rc::new(f.clone()));
                    }
                    self.reached.borrow_mut().push(Reach::Body(k.clone()));
                }
                self.absorb(&r);
            }
        }
        if let Some(f) = given {
            return Some(Body::Given(f));
        }
        self.made.borrow().get(k).map(|f| Body::Made(f.clone()))
    }
    /// Takes the domains a reached body declares, each with its rows, and what it gives sets.
    fn absorb(&self, r: &Reached) {
        let mut doms = self.domains.borrow_mut();
        for (i, dom) in &r.domains {
            if !doms.contains_key(i) {
                self.rows.extend(self.d.dom_rows(i));
            }
            doms.insert(i.clone(), dom.clone());
        }
        join_adds(&mut self.adds.borrow_mut(), &r.adds);
    }
}

struct Link<'a> {
    d: &'a dyn Items,
    names: &'a dyn Names,
    /// The `trace` role's fns (contract 8).
    trace: &'a [FnId],
    /// Decls' one impl choice, each linked type asked as the checker's type it is (R08.1.2).
    choice: Choice<'a>,
    structs_in: &'a dyn Fn(StructId) -> Vec<Ty>,
    globals_in: &'a [GlobalDecl<Ty>],
    /// Each domain's lowered row, the program's and those of the bodies link made.
    domains: std::cell::RefCell<BTreeMap<DomId, Dom>>,
    /// The rows of those domains, which `choice` finds impls among.
    rows: &'a cpl_next_decls::decls::Rows,
    generic: &'a dyn Generics,
    bodies: &'a dyn Bodies,
    /// The bodies link made of what `bodies` gave, the keys it asked for, and what it reached
    /// beyond the program's lowering, in order.
    made: std::cell::RefCell<HashMap<FuncKey, std::rc::Rc<Func<Ty>>>>,
    asked_bodies: std::cell::RefCell<HashSet<FuncKey>>,
    reached: std::cell::RefCell<Vec<Reach>>,
    /// Each instance copy made, by its key: its fn and type arguments; and each instance asked,
    /// with the instance whose body asked for it: the chain a growth is said along.
    made_by: HashMap<FuncKey, (FnId, Vec<Ty>)>,
    asker: HashMap<(FnId, Vec<Ty>), (FnId, Vec<Ty>)>,
    asked: HashMap<(FnId, Vec<Ty>), Option<u64>>,
    /// The instance being made, whose body asks for the instances it calls.
    linking: FuncKey,
    /// What every body reached so far gives sets: the top level's, then each body's.
    adds: std::cell::RefCell<SetAdds>,
    keys: Vec<InstKey>,
    index: HashMap<InstKey, usize>,
    structs: HashMap<CTy, Vec<CTy>>,
    sums: HashMap<CTy, Vec<CTy>>,
    /// What each call adds to the set it passes (`SetTy::AddedAt`), per instance's values, each
    /// global's sets and each closed fn's own; the grown sets that read each one; and those
    /// whose sets they read have changed since they were grown.
    added: HashMap<Grown, Added>,
    /// The sets that read each grown set, in the order they first read it.
    readers: HashMap<Grown, Vec<Grown>>,
    stale: std::collections::VecDeque<Grown>,
    /// The sets being grown, innermost last; the reads being gathered for a callee's arguments;
    /// how many reads into a key's or a type's sets, and into a callee's key, are open; and
    /// whether a set was found to hold itself.
    growing: Vec<Frame>,
    gathering: Vec<Gather>,
    nest: usize,
    lookup: usize,
    held_itself: bool,
    /// The lambdas whose named sets are being read, so one met inside itself keeps all.
    named_busy: std::collections::HashSet<FuncKey>,
    /// Each library const a body reads, by item, to the global link gave it; the rows of
    /// those globals, after the program's; and the consts each generic body reads.
    consts: BTreeMap<cpl_next_ir::ids::ItemNo, usize>,
    /// Each top-level value's global, as its row says.
    tops: HashMap<cpl_next_ir::ty::TopValueId, usize>,
    const_rows: Vec<GlobalRow>,
    const_reads: HashMap<FuncKey, BTreeSet<cpl_next_ir::ids::ItemNo>>,
    named: HashMap<FuncKey, BTreeSet<usize>>,
    errors: Vec<Msg>,
    globals: Vec<CTy>,
    /// The locals of the instance being made, to type its places.
    frame: Vec<CTy>,
    /// The trace role's instance for each type an event shows (`Program::shown`).
    shown: HashMap<CTy, InstKey>,
    /// The closures whose captures are being read, so one met inside itself is not entered.
    captures_busy: HashSet<InstKey>,
}
struct Env<'e> {
    targs: &'e [CTy],
    sets: &'e [CSet],
    /// A closed fn whose own sets are being grown: its set parameters are those grown sets.
    own: Option<FnId>,
    /// The grown sets each set argument, and the type arguments, were read from, for a callee's
    /// sets read under its caller's: what a set built here holds of them, and how.
    deps: &'e [Vec<(Grown, Read)>],
    targ_deps: &'e [(Grown, Read)],
}

const LIMIT: usize = 400;

/// The type parameters of `s` that a field of it, or of one of its variants, holds.
fn held_params(
    d: &dyn Items,
    structs: &dyn Fn(StructId) -> Vec<Ty>,
    s: StructId,
) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    let payloads = d.s(s).variants.iter().map(|(_, p)| *p);
    (std::iter::once(s).chain(payloads))
        .flat_map(structs)
        .for_each(|t| params_in(&t, &mut out));
    out
}

/// A trait's fn as an item with no `Self` (`+` passed uncalled): it has no impl, and nothing runs it.
fn selfless(d: &dyn Items, key: &InstKey) -> bool {
    let FuncKey::Decl(m) = key.func else {
        return false;
    };
    d.f(m).bodiless() && (key.targs.first()).is_none_or(|t| *t == CTy::Error)
}
/// The key of a generic fn item as a value nothing calls (`type_of(max)`), one for every
/// instance of the fn (R08.1.10): no body runs under it.
fn item_value(d: &dyn Items, key: &InstKey) -> bool {
    let FuncKey::Decl(m) = key.func else {
        return false;
    };
    key.targs.is_empty() && !d.f(m).generics.is_empty()
}
/// An item value's instance: a value with nothing to run, so no frame and no body.
fn value_only(f: &Func<Ty>) -> Func<CTy> {
    Func {
        key: f.key.clone(),
        name: f.name.clone(),
        params: Vec::new(),
        n_captures: 0,
        names: Vec::new(),
        vars: Vec::new(),
        temps: Vec::new(),
        locals: Vec::new(),
        body: Vec::new(),
        ret: CTy::Unit,
        region: None,
        line: f.line,
        sites: f.sites.clone(),
        origins: f.origins.clone(),
        views: Vec::new(),
        drops: Vec::new(),
        maker: f.maker.clone(),
        shown: f.shown.clone(),
        guards: Vec::new(),
        fast: None,
        declared: Vec::new(),
    }
}
fn doms_of(t: &CTy, out: &mut Vec<cpl_next_ir::ty::DomId>) {
    match t {
        CTy::Dom(d) => out.push(d.clone()),
        CTy::Raw(e) | CTy::Ref(e) => doms_of(e, out),
        CTy::Struct(_, ts, sets) => {
            ts.iter().for_each(|t| doms_of(t, out));
            sets.iter()
                .flatten()
                .for_each(|k| k.targs.iter().for_each(|t| doms_of(t, out)));
        }
        CTy::Fn(_, _, set) => set
            .iter()
            .for_each(|k| k.targs.iter().for_each(|t| doms_of(t, out))),
        CTy::Clo(k) => k.targs.iter().for_each(|t| doms_of(t, out)),
        _ => {}
    }
}

/// A key link reached that lowering gave no fn: lowering and link disagree on the program.
fn unlowered(k: &FuncKey) -> Msg {
    Msg::internal(format!("link reached {k:?}, which has no lowered fn"))
}

/// A fn with one instance: no type parameters, sets or context of its own or its owner's,
/// and no closure in its signature.
fn closed_fn(d: &dyn Items, f: FnId) -> bool {
    let fd = d.f(f);
    let owner_open =
        matches!(&fd.self_ty, Some(Ty::Struct(_, ts, ss)) if !ts.is_empty() || !ss.is_empty());
    fd.generics.is_empty()
        && fd.uses.is_empty()
        && fd.intrinsic.is_none()
        && !owner_open
        && !matches!(fd.owner, Some(cpl_next_decls::decls::Owner::Trait(_)))
}

/// What link reads, each answer by id: the views the query database serves per item.
#[derive(Clone, Copy)]
pub struct Inputs<'a> {
    pub items: &'a dyn Items,
    /// Which modules are the user's program: its fns' and bindings' events (contract 8).
    pub names: &'a dyn Names,
    /// The `trace` role's fns, every one of which an events build instances.
    pub marks: &'a dyn Marks,
    pub fns: &'a dyn Generics,
    /// The bodies beyond `fns` link reaches, each answered by its key.
    pub bodies: &'a dyn Bodies,
    /// What the top level gives sets.
    pub adds: &'a SetAdds,
    /// Each struct's lowered layout: its fields' types, constants settled.
    pub structs: &'a dyn Fn(StructId) -> Vec<Ty>,
    /// The lowered globals, by `GlobalId`: types lent where ownership's before-pass marked them.
    pub globals: &'a [GlobalDecl<Ty>],
    /// Each domain's lowered row, by id.
    pub domains: &'a BTreeMap<DomId, Dom>,
}

/// The items one build links: every lowered fn, and the program's globals in order.
pub struct Roots {
    pub fns: Vec<FuncKey>,
    pub globals: Vec<GlobalId>,
}

/// A closure in a signature takes its set from the calls that reach the fn.
/// Returns the program and what it reached beyond `v.fns`.
pub fn link(v: Inputs, roots: &Roots, events: bool) -> (Program, Vec<Reach>) {
    let (d, generic) = (v.items, v.fns);
    let rows: cpl_next_decls::decls::Rows = v.domains.keys().flat_map(|k| d.dom_rows(k)).collect();
    let mut l = Link {
        d,
        names: v.names,
        trace: v.marks.role_fns(cpl_next_decls::decls::Role::Trace),
        choice: Choice::new(cpl_next_decls::decls::Impls {
            items: d,
            rows: Some(&rows),
            memo: None,
        }),
        structs_in: v.structs,
        globals_in: v.globals,
        domains: std::cell::RefCell::new(v.domains.clone()),
        rows: &rows,
        generic,
        bodies: v.bodies,
        made: Default::default(),
        asked_bodies: Default::default(),
        reached: Default::default(),
        made_by: HashMap::new(),
        asker: HashMap::new(),
        asked: HashMap::new(),
        linking: FuncKey::Main,
        adds: std::cell::RefCell::new(v.adds.clone()),
        keys: Vec::new(),
        index: HashMap::new(),
        structs: HashMap::new(),
        sums: HashMap::new(),
        added: HashMap::new(),
        readers: HashMap::new(),
        stale: std::collections::VecDeque::new(),
        growing: Vec::new(),
        gathering: Vec::new(),
        nest: 0,
        lookup: 0,
        held_itself: false,
        named_busy: std::collections::HashSet::new(),
        consts: BTreeMap::new(),
        tops: (v.globals.iter().enumerate())
            .filter_map(|(g, d)| Some((d.row.binds?, g)))
            .collect(),
        const_rows: Vec::new(),
        const_reads: HashMap::new(),
        named: HashMap::new(),
        errors: Vec::new(),
        globals: Vec::new(),
        frame: Vec::new(),
        shown: HashMap::new(),
        captures_busy: HashSet::new(),
    };
    let none = Env {
        targs: &[],
        sets: &[],
        own: None,
        deps: &[],
        targ_deps: &[],
    };
    l.globals = (roots.globals.iter())
        .map(|g| l.ty(&v.globals[g.0].ty, &none).unlent().clone())
        .collect();
    let main = l.intern(InstKey {
        func: FuncKey::Main,
        targs: vec![],
        sets: vec![],
    });
    // Every closed fn of the program is an instance too, called or not, so ownership checks
    // each one once; a backend emits only what main reaches. A root's body is the program's
    // lowering or the one link asks for.
    let mut closed: Vec<FuncKey> = (roots.fns.iter())
        .filter(|k| l.body(k).is_some_and(|g| g.line != 0))
        .filter(|k| matches!(k, FuncKey::Decl(f) if closed_fn(d, *f)))
        .cloned()
        .collect();
    closed.sort_by(|a, b| a.cmp_in(b, d));
    // Uncalled, a fn's sets are what its own body puts there, which may hold closures that
    // name those sets: grown from empty until they hold all of it.
    for func in closed {
        let FuncKey::Decl(f) = func else { continue };
        let fd = d.f(f);
        let own = Env {
            targs: &[],
            sets: &[],
            own: Some(f),
            deps: &[],
            targ_deps: &[],
        };
        let sets: Vec<CSet> = (0..fd.n_sets + fd.n_ret_sets)
            .map(|i| l.set_of(&SetTy::Param(i), &own))
            .collect();
        for k in sets.iter().flatten() {
            l.intern(k.clone());
        }
        l.intern(InstKey {
            func,
            targs: vec![],
            sets,
        });
    }
    let mut insts: Vec<Func<CTy>> = Vec::new();
    let mut next = 0;
    let mut traced = !events;
    let mut made = std::collections::HashMap::new();
    loop {
        while next < l.keys.len() {
            let key = l.keys[next].clone();
            let Some(body) = l.body(&key.func) else {
                l.errors.push(unlowered(&key.func));
                break;
            };
            let f = &*body;
            *made.entry(key.func.decl()).or_insert(0usize) += 1;
            if made[&key.func.decl()] > LIMIT {
                // R08.2.10's edges stop at a trait's fn; until they follow it to the impl, this
                // limit is what finds growth through dispatch.
                let text =
                    cpl_diag::msgs::ir::GROWING_INSTANTIATION_THROUGH_A_TRAIT.say(&[&f.name]);
                let m = Msg::verdict(cpl_diag::codes::GROWING_INSTANTIATION, text);
                let decl = key
                    .func
                    .decl()
                    .or_else(|| f.maker.as_ref().and_then(FuncKey::decl));
                l.errors.push(match decl {
                    Some(g) => Msg::at(d.f(g).span.clone(), m),
                    None => m,
                });
                break;
            }
            // A fn used at a domain declared in its own body: inside that instance the type
            // argument and the local domain would be one type with two sizes. A run-time value
            // has to be keyed by its binding for this to run; until then it is refused.
            let owner = match &key.func {
                FuncKey::Decl(f) | FuncKey::Ctx(f, _) => Some(*f),
                FuncKey::Lambda(_) => f.maker.as_ref().and_then(FuncKey::decl),
                FuncKey::Main | FuncKey::Case | FuncKey::Const(_) => None,
            };
            let mut doms = Vec::new();
            key.targs.iter().for_each(|t| doms_of(t, &mut doms));
            if let Some(d) = doms
                .iter()
                .find(|d| owner.is_some() && l.domains.borrow()[*d].owner == owner)
            {
                l.errors.push(
                    Unbuilt::DomainTypeArg {
                        func: f.name.clone(),
                        domain: Some(l.domains.borrow()[d].name.clone()),
                    }
                    .into(),
                );
                break;
            }
            let env = Env {
                targs: &key.targs,
                sets: &key.sets,
                own: None,
                deps: &[],
                targ_deps: &[],
            };
            l.reach_consts(&key.func, f);
            l.linking = key.func.clone();
            let mut inst = match item_value(d, &key) {
                true => value_only(f),
                false => l.instance(f, &env),
            };
            if selfless(d, &key) {
                inst.body.clear();
            }
            insts.push(inst);
            next += 1;
        }
        if traced || !l.errors.is_empty() {
            break;
        }
        traced = true;
        l.trace_instances(&insts);
    }
    // Instances made while typing the globals.
    while insts.len() < l.keys.len() && made.values().all(|n| *n <= LIMIT) {
        let key = l.keys[insts.len()].clone();
        let Some(body) = l.body(&key.func) else {
            l.errors.push(unlowered(&key.func));
            break;
        };
        let f = &*body;
        l.reach_consts(&key.func, f);
        l.linking = key.func.clone();
        let env = Env {
            targs: &key.targs,
            sets: &key.sets,
            own: None,
            deps: &[],
            targ_deps: &[],
        };
        let mut inst = match item_value(d, &key) {
            true => value_only(f),
            false => l.instance(f, &env),
        };
        if selfless(d, &key) {
            inst.body.clear();
        }
        insts.push(inst);
    }
    l.init_consts(&mut insts, main);
    let globals = l.globals.clone();
    let mut global_rows: Vec<GlobalRow> = v.globals.iter().map(|g| g.row.clone()).collect();
    global_rows.append(&mut l.const_rows);
    let reached = l.reached.take();
    let mut p = Program {
        insts,
        index: l.index,
        shown: l.shown,
        main,
        globals,
        global_rows,
        domains: l.domains.take(),
        structs: l.structs,
        sums: l.sums,
        shares: HashMap::new(),
        origins: Vec::new(),
        hidden: Vec::new(),
        errors: l.errors,
    };
    number_origins(&mut p);
    if p.errors.is_empty() {
        let mine = events.then(|| events::program_fns(v.names, v.items, &p.insts));
        thread_values(&mut p, mine.as_ref());
    }
    if p.errors.is_empty() {
        check_finite(&mut p);
    }
    (p, reached)
}

impl Link<'_> {
    /// Contract 8: for the type of each value an event can show, a parameter or result of a fn
    /// of the user's file or a top-level binding, the instance of the one `trace` role fn whose
    /// parameter takes it. A type no such fn takes gets none, and its events show no value; two
    /// that take one type are E0202. Nor does a type that holds a fn, such as a map view:
    /// showing it could run the program's code, and a trace never changes a run (Rtrace.9).
    fn trace_instances(&mut self, insts: &[Func<CTy>]) {
        let fillers = self.trace.to_vec();
        if fillers.is_empty() {
            return;
        }
        let mut tys = Vec::new();
        let program = events::program_fns(self.names, self.d, insts);
        for i in insts {
            let mine =
                matches!(&i.key, FuncKey::Decl(g) | FuncKey::Ctx(g, _) if program.contains(g));
            if mine && i.region.is_none() {
                let params = i.params[i.n_captures..].iter().map(|(l, _)| &i.locals[*l]);
                tys.extend(params.chain([&i.ret]).map(|t| t.unlent().clone()));
            }
        }
        let top = |g: usize| (self.globals_in.get(g)).is_some_and(|x| x.row.top && !x.row.temp);
        let tops = (self.globals.iter().enumerate()).filter(|(g, _)| top(*g));
        tys.extend(tops.map(|(_, t)| t.clone()));
        cpl_next_ir::order::sort_in(&mut tys, self.d);
        tys.dedup();
        tys.retain(|t| !self.holds_fn(t, &mut HashSet::new()));
        let mut said = HashSet::new();
        for t in tys {
            let mut taking: Vec<(FnId, Vec<CTy>)> = Vec::new();
            for &f in &fillers {
                let d = self.d;
                let fd = d.f(f);
                let mut binds = vec![None; fd.generics.len()];
                let Some(param) = fd.params.first() else {
                    continue;
                };
                if !fit_cty(&param.ty, &t, &mut binds) {
                    continue;
                }
                let Some(targs) = binds.into_iter().collect::<Option<Vec<CTy>>>() else {
                    continue;
                };
                let env = Env {
                    targs: &targs,
                    sets: &[],
                    own: None,
                    deps: &[],
                    targ_deps: &[],
                };
                let holds = (fd.bounds.iter())
                    .all(|(i, b)| self.has_bound(&Ty::Param(*i), b.tr, &b.args, &env));
                if holds {
                    taking.push((f, targs));
                }
            }
            let Some((first, targs)) = taking.first().cloned() else {
                continue;
            };
            for (again, _) in &taking[1..] {
                if said.insert((first, *again)) {
                    let msg = format!(
                        "a second `@role(trace)` fn taking the values `{}` takes",
                        self.d.f(first).name
                    );
                    let at = self.d.f(*again).span.clone();
                    let code = cpl_diag::codes::DUPLICATE_DEFINITION;
                    self.errors.push(Msg::at(at, Msg::verdict(code, msg)));
                }
            }
            let key = InstKey {
                func: FuncKey::Decl(first),
                targs,
                sets: vec![],
            };
            self.intern(key.clone());
            self.shown.insert(t, key);
        }
    }
    fn parts(&self, t: &CTy) -> Vec<CTy> {
        parts(&self.structs, &self.sums, t)
    }
    /// Whether a value of type `t` holds a fn value, in itself or in any part.
    fn holds_fn(&self, t: &CTy, seen: &mut HashSet<CTy>) -> bool {
        match t {
            CTy::Fn(..) => true,
            CTy::Ref(e) | CTy::Lent(e) => self.holds_fn(e, seen),
            _ => seen.insert(t.clone()) && self.parts(t).iter().any(|p| self.holds_fn(p, seen)),
        }
    }
    fn instance(&mut self, f: &Func<Ty>, env: &Env) -> Func<CTy> {
        // A closure's lent captures stay pointers; every other local owns its value.
        let lent_caps: Vec<usize> = f.params[..f.n_captures].iter().map(|(l, _)| *l).collect();
        let locals: Vec<CTy> = (f.locals.iter().enumerate())
            .map(|(i, t)| match self.ty(t, env) {
                t if lent_caps.contains(&i) => t,
                t => t.unlent().clone(),
            })
            .collect();
        self.frame = locals.clone();
        Func {
            key: f.key.clone(),
            name: f.name.clone(),
            params: f.params.clone(),
            n_captures: f.n_captures,
            names: f.names.clone(),
            vars: f.vars.clone(),
            temps: f.temps.clone(),
            locals,
            body: self.block(&f.body, env),
            ret: self.ty(&f.ret, env).unlent().clone(),
            region: f.region.as_ref().map(|(lend, t)| (*lend, self.ty(t, env))),
            line: f.line,
            sites: f.sites.clone(),
            origins: f.origins.clone(),
            views: Vec::new(),
            drops: Vec::new(),
            maker: f.maker.clone(),
            shown: f.shown.clone(),
            guards: Vec::new(),
            fast: f.fast,
            declared: (f.locals.iter())
                .map(|t| Declared::of(t, self.structs_in))
                .collect(),
        }
    }
    /// `e.v` through a row bound `R: (u: V, v: V, ..)`: a record meets the row trait by its
    /// fields (R08.4.1), so at this instance's record the getter is the read of field `v`.
    fn row_read(
        &mut self,
        t: &Target<Ty>,
        args: &[Arg<CTy>],
        at: Site,
        env: &Env,
    ) -> Option<EK<CTy>> {
        let Target::Trait {
            tr,
            method,
            self_ty,
            ..
        } = t
        else {
            return None;
        };
        if !self.d.t(*tr).row {
            return None;
        }
        let CTy::Struct(s, ..) = self.targ(self_ty, env).unlent().clone() else {
            return None;
        };
        let sd = self.d.s(s);
        if !sd.record {
            return None;
        }
        let i = (sd.fields.iter()).position(|(n, _)| *n == *method)?;
        let Some(Arg::Value(Expr {
            kind: EK::Copy(p) | EK::Pass(p, ..),
            ..
        })) = args.first()
        else {
            self.errors.push(Msg::internal(format!(
                "a row getter `{}` reads a record that is no place",
                self.d.text(*method)
            )));
            return Some(EK::Intr(Intr::Unset, Vec::new(), at));
        };
        let base = match self.place_ty(p) {
            Some(CTy::Lent(_)) => Place::Through(Box::new(p.clone())),
            _ => p.clone(),
        };
        let f = Place::Field(Box::new(base), i);
        Some(EK::Copy(match self.place_ty(&f) {
            Some(CTy::Lent(_)) => Place::Through(Box::new(f)),
            _ => f,
        }))
    }
    /// `p` read through each lent slot on its path.
    fn place(&self, p: &Place<Ty>) -> Place {
        let sub = |b: &Place<Ty>| Box::new(self.place(b));
        match p {
            Place::Field(b, i) => {
                let f = Place::Field(sub(b), *i);
                match self.place_ty(&f) {
                    Some(CTy::Lent(_)) => Place::Through(Box::new(f)),
                    _ => f,
                }
            }
            Place::Variant(b, i) => Place::Variant(sub(b), *i),
            Place::Deref(b) => Place::Deref(sub(b)),
            // A lent capture of a plain value is the value itself.
            Place::Through(b) => {
                let b = self.place(b);
                match self.place_ty(&b) {
                    Some(CTy::Lent(_)) => Place::Through(Box::new(b)),
                    _ => b,
                }
            }
            Place::Slot(b, l) => Place::Slot(sub(b), *l),
            Place::Local(_) | Place::Global(_) | Place::Named(_) => self.numbered(p),
        }
    }
    /// `p` with each const it names the global link gave it.
    fn numbered(&self, p: &Place<Ty>) -> Place {
        let sub = |b: &Place<Ty>| Box::new(self.numbered(b));
        match p {
            Place::Local(l) => Place::Local(*l),
            Place::Global(g) => Place::Global(*g),
            // `reach_consts` numbered every const a body names before it is linked.
            Place::Named(cpl_next_ir::whole::Named::Const(c)) => {
                Place::Global(self.consts.get(c).copied().unwrap_or(self.globals.len()))
            }
            Place::Named(cpl_next_ir::whole::Named::Top(t)) => {
                Place::Global(self.tops.get(t).copied().unwrap_or(self.globals.len()))
            }
            Place::Field(b, i) => Place::Field(sub(b), *i),
            Place::Variant(b, i) => Place::Variant(sub(b), *i),
            Place::Deref(b) => Place::Deref(sub(b)),
            Place::Slot(b, l) => Place::Slot(sub(b), *l),
            Place::Through(b) => Place::Through(sub(b)),
        }
    }
    fn place_ty(&self, p: &Place) -> Option<CTy> {
        match p {
            Place::Local(l) => self.frame.get(*l).cloned(),
            Place::Global(g) => self.globals.get(*g).cloned(),
            Place::Named(c) => match *c {},
            Place::Field(b, i) => self.structs.get(&self.place_ty(b)?)?.get(*i).cloned(),
            Place::Variant(b, i) => self.sums.get(&self.place_ty(b)?)?.get(*i).cloned(),
            Place::Deref(b) | Place::Through(b) | Place::Slot(b, _) => match self.place_ty(b)? {
                CTy::Ref(t) | CTy::Lent(t) | CTy::Raw(t) => Some(*t),
                _ => None,
            },
        }
    }
    fn intern(&mut self, k: InstKey) -> usize {
        if let Some(i) = self.index.get(&k) {
            return *i;
        }
        self.keys.push(k.clone());
        self.index.insert(k, self.keys.len() - 1);
        self.keys.len() - 1
    }
    /// A type argument as written: a constant range keeps its ends, so its instance is its own.
    fn targ(&mut self, t: &Ty, env: &Env) -> CTy {
        match t {
            Ty::Range(lo, hi) => CTy::Range(*lo, *hi),
            Ty::RangeTo(d, m, lo, k) => CTy::RangeTo(Box::new(self.targ(d, env)), *m, *lo, *k),
            Ty::Param(i) => {
                self.read_targs(env);
                env.targs.get(*i).cloned().unwrap_or(CTy::Error)
            }
            t => self.ty(t, env),
        }
    }
    fn ty(&mut self, t: &Ty, env: &Env) -> CTy {
        match t {
            // Read off the argument as linked, so a pack's lent item is lent (R08.2.13).
            Ty::Field(e, k) => {
                let of = self.targ(e, env).unlent().clone();
                (self.structs.get(&of))
                    .and_then(|fs| fs.get(*k))
                    .cloned()
                    .unwrap_or(CTy::Error)
            }
            Ty::Int | Ty::Range(..) | Ty::RangeOf(_) | Ty::RangeTo(..) | Ty::RangeEnds { .. } => {
                CTy::Int
            }
            // Check has evaluated every constant argument; one it left unresolved (a struct
            // field's, which link still reads from decls) has no instance.
            Ty::Const(ConstArg::Int(k)) => CTy::Const(*k),
            Ty::Const(ConstArg::At(_)) => {
                let what = "a constant argument check did not work out reached link (a field naming a constant still being worked out)";
                if !self.errors.iter().any(|m| m.text == what) {
                    self.errors.push(Msg::internal(what));
                }
                CTy::Error
            }
            Ty::Bool => CTy::Bool,
            Ty::Char => CTy::Char,
            Ty::U64 => CTy::U64,
            Ty::I128 => CTy::I128,
            Ty::F64 => CTy::F64,
            Ty::Unit => CTy::Unit,
            Ty::Raw(e) => CTy::Raw(Box::new(self.ty(e, env))),
            Ty::Ref(e) => CTy::Ref(Box::new(self.ty(e, env))),
            // The place a `mut` parameter is lent has the parameter's own type.
            Ty::Mut(e) => self.ty(e, env),
            Ty::Lent(e) => match self.ty(e, env) {
                CTy::Lent(t) => CTy::Lent(t),
                t => {
                    // What each closure a value of `t` can hold captures, as its instance has
                    // them; one met inside its own captures is left out, so it holds storage.
                    let mut caps: HashMap<InstKey, Vec<CTy>> = HashMap::new();
                    let mut seen = HashSet::new();
                    let mut todo = vec![t.clone()];
                    while let Some(s) = todo.pop() {
                        if !seen.insert(s.clone()) {
                            continue;
                        }
                        let keys: Vec<InstKey> = match &s {
                            CTy::Struct(..) => {
                                todo.extend(self.parts(&s));
                                continue;
                            }
                            CTy::Clo(k) => vec![(**k).clone()],
                            CTy::Fn(_, _, ms) => ms.clone(),
                            _ => continue,
                        };
                        for k in keys {
                            if caps.contains_key(&k) || self.captures_busy.contains(&k) {
                                continue;
                            }
                            let Some(body) = self.body(&k.func) else {
                                continue;
                            };
                            let f = &*body;
                            self.captures_busy.insert(k.clone());
                            let env = Env {
                                targs: &k.targs,
                                sets: &k.sets,
                                own: None,
                                deps: &[],
                                targ_deps: &[],
                            };
                            let cs: Vec<CTy> = (f.params[..f.n_captures].iter())
                                .map(|(l, _)| self.ty(&f.locals[*l], &env))
                                .collect();
                            self.captures_busy.remove(&k);
                            todo.extend(cs.iter().cloned());
                            caps.insert(k, cs);
                        }
                    }
                    cpl_next_ir::prog::lent_slot(t, &|s| self.parts(s), &|k| caps.get(k).cloned())
                }
            },
            Ty::Param(i) | Ty::AnyRange(i) => {
                self.read_targs(env);
                match env.targs.get(*i) {
                    Some(CTy::Range(..) | CTy::RangeTo(..)) => CTy::Int,
                    t => t.cloned().unwrap_or(CTy::Error),
                }
            }
            Ty::Dom(d) => CTy::Dom(d.clone()),
            Ty::Struct(d, ts, ss) => {
                // A lend changes a struct only through a field that holds it: `Version<S>`
                // keeps no `S`, so `Version<lent Arr>` is `Version<Arr>`.
                let held = held_params(self.d, self.structs_in, *d);
                let ts: Vec<CTy> = (ts.iter().enumerate())
                    .map(|(i, t)| match self.targ(t, env) {
                        t if held.contains(&i) => t,
                        t => t.unlent().clone(),
                    })
                    .collect();
                let ss: Vec<CSet> = ss.iter().map(|s| self.set(s, env)).collect();
                let out = CTy::Struct(*d, ts.clone(), ss.clone());
                if !self.structs.contains_key(&out) {
                    self.structs.insert(out.clone(), Vec::new());
                    let fields = (self.structs_in)(*d);
                    let inner = Env {
                        targs: &ts,
                        sets: &ss,
                        own: None,
                        deps: &[],
                        targ_deps: &[],
                    };
                    let fs = fields.iter().map(|t| self.ty(t, &inner)).collect();
                    self.structs.insert(out.clone(), fs);
                    let own: Vec<Ty> = (0..ts.len()).map(Ty::Param).collect();
                    let payloads: Vec<CTy> = (self.d.s(*d).variants.clone().iter())
                        .map(|(_, p)| self.ty(&Ty::Struct(*p, own.clone(), Vec::new()), &inner))
                        .collect();
                    if !payloads.is_empty() {
                        self.sums.insert(out.clone(), payloads);
                    }
                }
                out
            }
            Ty::Fn(ps, r, s) => CTy::Fn(
                ps.iter()
                    .map(|p| self.ty(p, env).unlent().clone())
                    .collect(),
                Box::new(self.ty(r, env).unlent().clone()),
                self.set(s, env),
            ),
            Ty::Clo(c) => match self.clo(c, env) {
                Some(k) => {
                    self.intern(k.clone());
                    CTy::Clo(Box::new(k))
                }
                // Only a local of the branch it is written in has its type, and that branch is
                // never linked: the local holds nothing.
                None => CTy::Unit,
            },
            Ty::Var(_) | Ty::Error => CTy::Error,
        }
    }
    fn fnref(&mut self, f: &FnRef, env: &Env) -> InstKey {
        let k = InstKey {
            func: match f.ctx {
                0 => FuncKey::Decl(f.decl),
                k => FuncKey::Ctx(f.decl, k),
            },
            targs: f.targs.iter().map(|t| self.targ(t, env)).collect(),
            sets: f.sets.iter().map(|s| self.set(s, env)).collect(),
        };
        self.per_instance(k)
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
        let c = match self.asked.get(&ask) {
            Some(c) => *c,
            None => {
                if let Some(by) = self.made_by.get(&self.linking) {
                    self.asker.insert(ask.clone(), by.clone());
                }
                // Each asker was asked before what it asks, so the chain ends.
                let mut chain = Vec::new();
                let mut up = self.asker.get(&ask);
                while let Some(d) = up {
                    chain.push(d.clone());
                    up = self.asker.get(d);
                }
                chain.reverse();
                let reach = Reach::Instance(g, ask.1.clone(), chain.clone());
                self.reached.borrow_mut().push(reach);
                let made = self.bodies.instance(g, &ask.1, &chain);
                let c = made.map(|(c, r)| {
                    self.absorb(&r);
                    let mut made = self.made.borrow_mut();
                    for f in &r.funcs {
                        made.insert(f.key.clone(), std::rc::Rc::new(f.clone()));
                    }
                    self.made_by.insert(FuncKey::Ctx(g, c), ask.clone());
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
    /// The set parameters a fn's generic IR names anywhere. A lambda's set argument counts only
    /// where that lambda names it: a set a nested closure is given but never uses is no set the
    /// fn around it names.
    fn params_named(&mut self, k: FuncKey) -> BTreeSet<usize> {
        if let Some(u) = self.named.get(&k) {
            return u.clone();
        }
        let body = self.body(&k);
        let (mut tys, mut sets) = (Vec::new(), Vec::new());
        if let Some(f) = &body {
            visit_types(f, &mut |t| tys.push(t), &mut |s| sets.push(s));
        }
        let mut n = Named::default();
        tys.into_iter().for_each(|t| n.ty(t));
        sets.into_iter().for_each(|s| n.set(s));
        self.named_busy.insert(k.clone());
        while let Some((id, ss)) = n.lambdas.pop() {
            let key = FuncKey::Lambda(id);
            let used = (!self.named_busy.contains(&key)).then(|| self.params_named(key));
            for (i, s) in ss.iter().enumerate() {
                if used.as_ref().is_none_or(|u| u.contains(&i)) {
                    n.set(s);
                }
            }
        }
        self.named_busy.remove(&k);
        self.named.insert(k, n.sets.clone());
        n.sets
    }
    fn clo(&mut self, c: &CloRef, env: &Env) -> Option<InstKey> {
        match c {
            CloRef::Item(f) => {
                let k = self.fnref(f, env);
                // A fn item nothing calls is one value of the item, not of an instance (R08.1.10).
                Some(match k.targs.contains(&CTy::Error) {
                    true => InstKey {
                        func: k.func,
                        targs: Vec::new(),
                        sets: Vec::new(),
                    },
                    false => k,
                })
            }
            CloRef::Lambda(id, ts, ss) => {
                let mark = self.reads_so_far();
                let targs: Vec<CTy> = ts.iter().map(|t| self.targ(t, env)).collect();
                // A lambda written in a branch of a bound test this instance does not take is
                // never made, so no set holds it (R08.2.9).
                let at = Env {
                    targs: &targs,
                    sets: &[],
                    own: None,
                    deps: &[],
                    targ_deps: &[],
                };
                let guards =
                    (self.body(&FuncKey::Lambda(*id))).map_or_else(Vec::new, |f| f.guards.clone());
                if (guards.iter())
                    .any(|(t, tr, args, taken)| self.has_bound(t, *tr, args, &at) != *taken)
                {
                    self.held_nothing(mark);
                    return None;
                }
                // A lambda is one instance per value of the parameters its body names. A set
                // parameter of the fn around it that it never mentions is left out of its
                // identity, so a closure passed to a recursive call of that fn (the callback
                // of a DFS) is one instance, not one per level.
                let used = self.params_named(FuncKey::Lambda(*id));
                let sets = ss
                    .iter()
                    .enumerate()
                    .map(|(i, s)| {
                        if used.contains(&i) {
                            self.set(s, env)
                        } else {
                            Vec::new()
                        }
                    })
                    .collect();
                Some(InstKey {
                    func: FuncKey::Lambda(*id),
                    targs,
                    sets,
                })
            }
        }
    }
    /// A trait's fn's context copy runs the picked fn's copy under the same values (R09.1.3).
    fn in_copy(&self, k: &mut InstKey, trait_fn: Option<FnId>, ctx: u64) {
        let FuncKey::Decl(g) = k.func else { return };
        if ctx == 0 {
            return;
        }
        let copy = match Some(g) == trait_fn {
            true => Some(FuncKey::Ctx(g, ctx)),
            false => trait_fn.and_then(|t| self.bodies.impl_copy(&FuncKey::Ctx(t, ctx), g)),
        };
        if let Some(c) = copy {
            k.func = c;
        }
    }
    /// What `f`'s body adds to its set `slot`.
    fn adds(&self, f: FnId, slot: usize) -> Option<SetTy> {
        self.body(&FuncKey::Decl(f));
        self.adds.borrow().adds(f, slot)
    }
    /// An impl's fn takes the sets its caller passes for its result after the impl's own.
    fn with_ret_sets(&self, k: &mut InstKey, ret: Vec<CSet>) {
        let Some(g) = k.func.decl() else {
            return;
        };
        let fd = self.d.f(g);
        if fd.n_ret_sets == 0 {
            return;
        }
        k.sets.resize(fd.n_sets, CSet::default());
        k.sets.extend(ret.into_iter().take(fd.n_ret_sets));
        k.sets.resize(fd.n_sets + fd.n_ret_sets, CSet::default());
    }
    fn block(&mut self, b: &[Stmt<Ty>], env: &Env) -> Vec<Stmt<CTy>> {
        b.iter()
            .map(|s| match s {
                Stmt::Let(l, e) => Stmt::Let(*l, self.expr(e, env)),
                Stmt::Assign(p, e) => Stmt::Assign(self.numbered(p), self.expr(e, env)),
                Stmt::Expr(e) => Stmt::Expr(self.expr(e, env)),
                Stmt::Fact(e) => Stmt::Fact(self.expr(e, env)),
                // A bound test is decided here; the branch it does not take is never linked,
                // so it may call what only the bound gives (R08.2.9).
                Stmt::If(c, a, b) => match &c.kind {
                    EK::HasBound(t, tr, args) => {
                        let v = self.has_bound(t, *tr, args, env);
                        let cond = Expr {
                            kind: EK::Bool(v),
                            ty: self.ty(&c.ty, env),
                            site: c.site,
                        };
                        match v {
                            true => Stmt::If(cond, self.block(a, env), Vec::new()),
                            false => Stmt::If(cond, Vec::new(), self.block(b, env)),
                        }
                    }
                    _ => Stmt::If(self.expr(c, env), self.block(a, env), self.block(b, env)),
                },
                Stmt::Loop(a, b, s) => Stmt::Loop(self.block(a, env), self.block(b, env), *s),
                Stmt::Switch(c, arms) => Stmt::Switch(
                    self.expr(c, env),
                    arms.iter().map(|a| self.block(a, env)).collect(),
                ),
                Stmt::Break => Stmt::Break,
                Stmt::Continue => Stmt::Continue,
                Stmt::Return(e) => Stmt::Return(e.as_ref().map(|e| self.expr(e, env))),
                Stmt::Check {
                    kind,
                    cond,
                    msg,
                    site,
                } => Stmt::Check {
                    kind: *kind,
                    cond: self.expr(cond, env),
                    msg: msg.clone(),
                    site: *site,
                },
                Stmt::Yield(e) => Stmt::Yield(self.expr(e, env)),
                Stmt::LendOut(p) => Stmt::LendOut(self.numbered(p)),
                Stmt::Drop(p) => Stmt::Drop(self.numbered(p)),
                Stmt::Event(ev) => Stmt::Event(EventPoint {
                    kind: ev.kind.clone(),
                    func: ev.func,
                    site: ev.site,
                    vals: ev.vals.iter().map(|v| self.expr(v, env)).collect(),
                }),
                Stmt::Region {
                    target,
                    args,
                    var,
                    lend,
                    body,
                    site,
                    body_site,
                } => {
                    let args = args.iter().map(|a| self.arg(a, env)).collect();
                    let body = self.block(body, env);
                    let target = match target {
                        Target::Value(c) => Some(Target::Value(Box::new(self.expr(c, env)))),
                        t => self.target(t, env).map(Target::Inst),
                    };
                    match target {
                        Some(target) => Stmt::Region {
                            target,
                            args,
                            var: *var,
                            lend: *lend,
                            body,
                            site: *site,
                            body_site: *body_site,
                        },
                        None => Stmt::Break,
                    }
                }
            })
            .collect()
    }
    /// The instance a call reaches. A method of a bound is resolved here, now that the type is known.
    fn target(&mut self, t: &Target<Ty>, env: &Env) -> Option<usize> {
        self.key(t, env).map(|k| self.intern(k))
    }
    fn key(&mut self, t: &Target<Ty>, env: &Env) -> Option<InstKey> {
        match t {
            Target::Fn(f) => Some(self.fnref(f, env)),
            Target::Case => Some(InstKey {
                func: FuncKey::Case,
                targs: vec![],
                sets: vec![],
            }),
            // A method of a bound: now the type is known, so the one impl is too.
            Target::Trait {
                tr,
                args,
                method,
                self_ty,
                targs,
                sets,
                ret,
                ctx,
            } => {
                let mut k = self.trait_key(tr, args, method, self_ty, env)?;
                k.targs.extend(targs.iter().map(|t| self.targ(t, env)));
                let tm = self.d.t(*tr).methods.get(method).copied();
                self.in_copy(&mut k, tm, *ctx);
                if let (Some(g), Some(tm)) = (k.func.decl(), tm) {
                    // The picked fn's own sets follow its impl's, as the trait fn's do its own.
                    let impl_sets = self.d.f(g).n_sets.saturating_sub(self.d.f(tm).n_sets);
                    k.sets.resize(impl_sets, CSet::default());
                    k.sets.extend(sets.iter().map(|s| self.set(s, env)));
                }
                if let Some(g) = k.func.decl() {
                    let mut out = vec![None; self.d.f(g).n_ret_sets];
                    let c = self.ty(ret, env);
                    ret_sets_in(&self.d.f(g).ret, &c, &mut out);
                    self.with_ret_sets(
                        &mut k,
                        out.into_iter().map(Option::unwrap_or_default).collect(),
                    );
                }
                Some(k)
            }
            Target::Inst(i) => Some(self.keys[*i].clone()),
            Target::Value(_) => None,
        }
    }

    /// The impl `t` takes for `tr` at `args`, by decls' choice (R08.1.2), with its parameters as
    /// linked types.
    fn chosen(
        &mut self,
        tr: TraitId,
        args: &[Ty],
        t: &CTy,
        env: &Env,
    ) -> Option<(ImplIdx, Vec<CTy>)> {
        let want: Vec<CTy> = args.iter().map(|a| self.targ(a, env)).collect();
        let tys: Vec<Ty> = want.iter().map(CTy::to_ty).collect();
        let c = self.choice.impl_for(tr, &tys, &t.to_ty())?;
        // The head's and the trait arguments' parameters as `t` and `args` have them, a lent
        // part kept; a parameter only a bound names is decls'.
        let im = self.choice.impls.imp(c.imp);
        let mut head = vec![None; im.generics.len()];
        fit_cty(&im.for_, t, &mut head);
        for (p, w) in im.trait_.args.iter().zip(&want) {
            fit_cty(p, w, &mut head);
        }
        let none = Env {
            targs: &[],
            sets: &[],
            own: None,
            deps: &[],
            targ_deps: &[],
        };
        let binds = (c.binds.iter().zip(head))
            .map(|(b, h)| h.unwrap_or_else(|| self.targ(b, &none)))
            .collect();
        Some((c.imp, binds))
    }
    /// Whether `t` is a domain meeting `tr` with no impl: its rows travel with it in `Whole` (S11).
    fn dom_row(&self, t: &CTy, tr: TraitId) -> bool {
        matches!(t, CTy::Dom(i) if self.domains.borrow()[i].impls.contains(&tr))
    }
    /// Whether `t` meets trait `tr` at `args` in this instance: an impl applies, or the type
    /// meets the trait without one (a domain, for `Domain`).
    fn has_bound(&mut self, t: &Ty, tr: TraitId, args: &[Ty], env: &Env) -> bool {
        let st = self.targ(t, env).unlent().clone();
        let bare = self.d.t(tr).inputs(args).is_empty();
        // A record meets a row trait by its fields, with no impl (R08.4.1).
        let row = self.d.t(tr).row && {
            let r = TraitRef {
                tr,
                args: args.iter().map(|a| self.targ(a, env).to_ty()).collect(),
            };
            self.choice.impls.row_holds(&st.to_ty(), &r)
        };
        row || (bare && self.dom_row(&st, tr)) || self.chosen(tr, args, &st, env).is_some()
    }
    fn trait_key(
        &mut self,
        tr: &TraitId,
        args: &[Ty],
        method: &Sym,
        self_ty: &Ty,
        env: &Env,
    ) -> Option<InstKey> {
        let k = self.trait_key_of(tr, args, method, self_ty, env)?;
        Some(self.per_instance(k))
    }
    fn trait_key_of(
        &mut self,
        tr: &TraitId,
        args: &[Ty],
        method: &Sym,
        self_ty: &Ty,
        env: &Env,
    ) -> Option<InstKey> {
        let st = self.targ(self_ty, env).unlent().clone();
        // `Self` of a trait's fn as an item nothing calls (`+` as a value): nothing runs it.
        if st == CTy::Error {
            return None;
        }
        // The impl's sets are its target's: a struct's, or a fn type's own set.
        let sets = match &st {
            CTy::Struct(_, _, ss) => ss.clone(),
            CTy::Fn(_, _, s) => vec![s.clone()],
            _ => Vec::new(),
        };
        let d = self.d;
        // The trait's own fn, with `Self` and the trait's arguments for its parameters:
        // what an impl leaves to the default, and what a type meeting the trait without
        // an impl (a domain, for `Domain`) runs.
        let default = |trait_args: Vec<CTy>| {
            (d.t(*tr).methods.get(method).copied())
                .filter(|&tm| !d.f(tm).bodiless())
                .map(|tm| InstKey {
                    func: FuncKey::Decl(tm),
                    targs: std::iter::once(st.clone()).chain(trait_args).collect(),
                    sets: Vec::new(),
                })
        };
        let found = match self.chosen(*tr, args, &st, env) {
            Some((k, binds)) => {
                let im = self.choice.impls.imp(k);
                match im.methods.get(method).copied() {
                    Some(m) if cpl_next_decls::decls::borrowed_default(d, im, m) => Some(InstKey {
                        func: FuncKey::Decl(m),
                        targs: vec![st.clone()],
                        sets: Vec::new(),
                    }),
                    Some(m) => Some(InstKey {
                        func: FuncKey::Decl(m),
                        targs: binds,
                        sets: sets.clone(),
                    }),
                    None => {
                        let env = Env {
                            targs: &binds,
                            sets: &sets,
                            own: None,
                            deps: &[],
                            targ_deps: &[],
                        };
                        default(im.trait_.args.iter().map(|t| self.ty(t, &env)).collect())
                    }
                }
            }
            None if self.dom_row(&st, *tr) => {
                default(args.iter().map(|t| self.ty(t, env)).collect())
            }
            None => None,
        };
        if found.is_none() {
            self.errors.push(Msg::internal(format!(
                "no impl provides `{}` for this type",
                d.text(*method)
            )));
        }
        found
    }
    fn arg(&mut self, a: &Arg<Ty>, env: &Env) -> Arg<CTy> {
        match a {
            Arg::Value(v) => Arg::Value(self.expr(v, env)),
            Arg::View(p) => Arg::View(self.place(p)),
            Arg::Lend(p) => Arg::Lend(self.numbered(p)),
        }
    }
    fn expr(&mut self, e: &Expr<Ty>, env: &Env) -> Expr<CTy> {
        let site = e.site;
        let ty = self.ty(&e.ty, env);
        let kind = match &e.kind {
            EK::Int(i) => EK::Int(*i),
            // A value parameter's read is the constant its instance is for (verify refuses one
            // left over).
            EK::TypeValue(t) => match self.targ(t, env) {
                CTy::Const(k) => EK::Int(k),
                // `type Z = Mod(p)`'s fresh singleton domain: its value is its `$lo` slot.
                CTy::Dom(d) => EK::DomLo(CTy::Dom(d)),
                t => EK::TypeValue(t),
            },
            EK::F64(b) => EK::F64(*b),
            EK::Bool(b) => EK::Bool(*b),
            EK::Text(t) => EK::Text(t.clone()),
            EK::Unit => EK::Unit,
            EK::Copy(p) => EK::Copy(self.place(p)),
            EK::Move(p) => EK::Move(self.place(p)),
            EK::Pass(p, view, s) => EK::Pass(self.place(p), *view, *s),
            // A value in a slot that isn't lent is copied (`Link::lent`).
            EK::Lent(p) if matches!(ty, CTy::Lent(_)) => EK::Lent(self.place(p)),
            EK::Lent(p) => EK::Copy(self.place(p)),
            EK::AddrOf(p) => EK::AddrOf(self.numbered(p)),
            EK::Tag(p) => EK::Tag(self.place(p)),
            // A range with constant ends is the domain of its integers (R04.2.18).
            EK::DomLen(t) => match self.targ(t, env) {
                CTy::Range(lo, hi) => EK::Int((hi - lo + 1).max(0)),
                CTy::RangeTo(d, m, lo, k) => {
                    // Its count is `D.count`'s: `Domain` has no other getter a range may end at.
                    if !matches!(
                        self.d.f(m).intrinsic,
                        Some(Intrinsic::Domain(DomainOp::Count))
                    ) {
                        let name = self.d.f(m).name.clone();
                        self.errors.push(Msg::internal(format!(
                            "a range type ends at `{name}`, which link has no count for"
                        )));
                    }
                    let int = |kind| Expr {
                        kind,
                        ty: CTy::Int,
                        site: 0,
                    };
                    let of = match *d {
                        CTy::Range(a, b) => EK::Int((b - a + 1).max(0)),
                        d => EK::DomLen(d),
                    };
                    let more = int(EK::Int(k - lo + 1));
                    EK::Intr(Intr::Add, vec![Arg::Value(int(of)), Arg::Value(more)], 0)
                }
                t => EK::DomLen(t),
            },
            EK::DomLo(t) => match self.targ(t, env) {
                CTy::Range(lo, _) | CTy::RangeTo(_, _, lo, _) => EK::Int(lo),
                t => EK::DomLo(t),
            },
            EK::DomHeld(t) => match self.targ(t, env) {
                CTy::Range(lo, _) | CTy::RangeTo(_, _, lo, _) => EK::Int(lo),
                _ => EK::Int(0),
            },
            EK::DomCounted(t) => EK::Bool(match self.targ(t, env) {
                CTy::Dom(d) => self.domains.borrow()[&d].counted,
                _ => false,
            }),
            EK::HasBound(t, tr, args) => EK::Bool(self.has_bound(t, *tr, args, env)),
            EK::MakeStruct(xs) => EK::MakeStruct(xs.iter().map(|x| self.expr(x, env)).collect()),
            EK::MakeClosure(xs) => EK::MakeClosure(xs.iter().map(|x| self.expr(x, env)).collect()),
            EK::Inject(x) => EK::Inject(Box::new(self.expr(x, env))),
            EK::Widen(x) => EK::Widen(Box::new(self.expr(x, env))),
            EK::MakeUnion(i, x) => EK::MakeUnion(*i, Box::new(self.expr(x, env))),
            EK::Intr(i, args, at) => {
                let args: Vec<Arg<CTy>> = args.iter().map(|a| self.arg(a, env)).collect();
                match cpl_next_ir::ops::decided(*i, &args) {
                    Some(b) => EK::Bool(b),
                    None => EK::Intr(*i, args, *at),
                }
            }
            EK::CallValue(c, args, at) => EK::CallValue(
                Box::new(self.expr(c, env)),
                args.iter().map(|a| self.arg(a, env)).collect(),
                *at,
            ),
            EK::Call(t, args, at) => {
                let args: Vec<Arg<CTy>> = args.iter().map(|a| self.arg(a, env)).collect();
                if let Some(read) = self.row_read(t, &args, *at, env) {
                    read
                } else {
                    // A method an impl gives as an intrinsic is that operation.
                    let key = self.key(t, env);
                    let intr = match &key {
                        Some(InstKey {
                            func: FuncKey::Decl(f),
                            ..
                        }) => self.d.f(*f).intrinsic.and_then(|i| i.op()),
                        _ => None,
                    };
                    match (intr, key) {
                        (Some(op), _) => EK::Intr(op, args, *at),
                        (None, Some(k)) => EK::Call(Target::Inst(self.intern(k)), args, *at),
                        // A call nothing runs (a method of a type nothing fixes) still has its type.
                        (None, None) => EK::Intr(Intr::Unset, Vec::new(), *at),
                    }
                }
            }
        };
        // A read of a place that is not a lent slot copies the value (a slot not lent is
        // unlent above), and an instance returns its value unlent: each is of that type.
        let ty = match (&kind, ty) {
            (EK::Copy(p) | EK::Pass(p, ..), CTy::Lent(t)) if matches!(self.place_ty(p), Some(s) if !matches!(s, CTy::Lent(_))) => {
                *t
            }
            (EK::Call(..) | EK::CallValue(..), CTy::Lent(t)) => *t,
            (_, ty) => ty,
        };
        Expr { site, kind, ty }
    }
}

/// A value must have a finite size. A closure that captures a function value
/// whose set contains that closure does not.
fn check_finite(p: &mut Program) {
    fn visit(p: &Program, t: &CTy, stack: &mut Vec<CTy>, bad: &mut bool) {
        if *bad
            || matches!(
                t,
                CTy::Int
                    | CTy::Bool
                    | CTy::Char
                    | CTy::U64
                    | CTy::I128
                    | CTy::F64
                    | CTy::Unit
                    | CTy::Raw(_)
                    | CTy::Ref(_)
                    | CTy::Lent(_)
                    | CTy::Dom(_)
                    | CTy::Error
            )
        {
            return;
        }
        if stack.contains(t) {
            *bad = true;
            return;
        }
        stack.push(t.clone());
        match t {
            CTy::Struct(..) => {
                for f in &p.parts(t) {
                    visit(p, f, stack, bad);
                }
            }
            CTy::Fn(_, _, ms) => {
                for k in ms {
                    visit(p, &CTy::Clo(Box::new(k.clone())), stack, bad);
                }
            }
            CTy::Clo(k) => {
                for c in p.captures(k) {
                    visit(p, &c, stack, bad);
                }
            }
            _ => {}
        }
        stack.pop();
    }
    let mut bad = false;
    for f in &p.insts {
        for t in &f.locals {
            visit(p, t, &mut Vec::new(), &mut bad);
        }
    }
    for t in &p.globals {
        visit(p, t, &mut Vec::new(), &mut bad);
    }
    if bad {
        p.errors.push(Msg::internal("a function value captures a function value that can hold itself, so it has no fixed size; keep the steps in a list and apply them in a loop"));
    }
}

/// Run-time values that types carry (the size of a domain) are passed here.
/// A function that needs the size of a domain it did not declare gets a hidden
/// leading parameter for it; a closure captures it when it is made. Which
/// functions need which is a whole-program question, so the link step answers it.
fn thread_values(
    p: &mut Program,
    events: Option<&std::collections::HashSet<cpl_next_ir::ty::FnId>>,
) {
    let n = p.insts.len();
    let (doms, rows) = (p.domains.clone(), p.global_rows.clone());
    let own = |key: &FuncKey, v: DomValue| own_place(&doms, &rows, key, v);
    fn uses(
        b: &[Stmt<CTy>],
        doms: &mut BTreeSet<DomValue>,
        calls: &mut BTreeSet<usize>,
        p: &Program,
        bad: &mut bool,
    ) {
        fn ex(
            e: &Expr<CTy>,
            doms: &mut BTreeSet<DomValue>,
            calls: &mut BTreeSet<usize>,
            p: &Program,
            bad: &mut bool,
        ) {
            match &e.kind {
                EK::DomLen(CTy::Dom(d)) => {
                    doms.insert(DomValue::Len(d.clone()));
                }
                EK::DomLo(CTy::Dom(d)) => {
                    doms.insert(DomValue::Lo(d.clone()));
                }
                EK::DomLen(_) => *bad = true,
                EK::MakeStruct(xs) => xs.iter().for_each(|x| ex(x, doms, calls, p, bad)),
                EK::MakeClosure(xs) => {
                    if let CTy::Clo(k) = &e.ty {
                        calls.insert(p.index[&**k]);
                    }
                    xs.iter().for_each(|x| ex(x, doms, calls, p, bad));
                }
                EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => ex(x, doms, calls, p, bad),
                EK::Intr(_, args, _) | EK::Call(_, args, _) => {
                    if let EK::Call(Target::Inst(j), _, _) = &e.kind {
                        calls.insert(*j);
                    }
                    for a in args {
                        if let Arg::Value(v) = a {
                            ex(v, doms, calls, p, bad);
                        }
                    }
                }
                EK::CallValue(c, args, _) => {
                    ex(c, doms, calls, p, bad);
                    for a in args {
                        if let Arg::Value(v) = a {
                            ex(v, doms, calls, p, bad);
                        }
                    }
                }
                _ => {}
            }
        }
        for s in b {
            match s {
                Stmt::Let(_, e) | Stmt::Assign(_, e) | Stmt::Expr(e) | Stmt::Return(Some(e)) => {
                    ex(e, doms, calls, p, bad)
                }
                Stmt::Check { cond, .. } => ex(cond, doms, calls, p, bad),
                Stmt::If(c, a, b2) => {
                    ex(c, doms, calls, p, bad);
                    uses(a, doms, calls, p, bad);
                    uses(b2, doms, calls, p, bad);
                }
                Stmt::Loop(a, b2, _) => {
                    uses(a, doms, calls, p, bad);
                    uses(b2, doms, calls, p, bad);
                }
                Stmt::Switch(c, arms) => {
                    ex(c, doms, calls, p, bad);
                    arms.iter().for_each(|a| uses(a, doms, calls, p, bad));
                }
                Stmt::Yield(e) => ex(e, doms, calls, p, bad),
                Stmt::Region {
                    target, args, body, ..
                } => {
                    if let Target::Inst(j) = target {
                        calls.insert(*j);
                    }
                    for a in args {
                        if let Arg::Value(v) = a {
                            ex(v, doms, calls, p, bad);
                        }
                    }
                    uses(body, doms, calls, p, bad);
                }
                _ => {}
            }
        }
    }
    let mut direct = vec![BTreeSet::new(); n];
    let mut calls = vec![BTreeSet::new(); n];
    let mut bad = None;
    for i in 0..n {
        let mut b = false;
        uses(&p.insts[i].body, &mut direct[i], &mut calls[i], p, &mut b);
        bad = bad.or(b.then_some(i));
    }
    if let Some(mine) = events {
        let shown = events::shown_by(p, mine);
        calls
            .iter_mut()
            .zip(shown)
            .for_each(|(js, ev)| js.extend(ev));
    }
    if let Some(i) = bad {
        let func = p.insts[i].shown.clone();
        p.errors
            .push(Unbuilt::DomainTypeArg { func, domain: None }.into());
        return;
    }
    // What each instance must be handed: what it or anything it calls uses, less what it can read itself.
    let mut needs: Vec<BTreeSet<DomValue>> = vec![BTreeSet::new(); n];
    loop {
        let mut changed = false;
        for i in 0..n {
            let mut want: BTreeSet<DomValue> = direct[i].clone();
            for j in &calls[i] {
                want.extend(needs[*j].iter().cloned());
            }
            want.retain(|d| own(&p.insts[i].key, d.clone()).is_none());
            if want != needs[i] {
                needs[i] = want;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    if !needs[p.main].is_empty() {
        p.errors.push(Msg::internal(
            "a domain's size is needed where the domain is not in scope",
        ));
        return;
    }
    // Hidden parameters come first, and count as captures: a closure holds them.
    let mut hidden: Vec<Vec<(DomValue, usize)>> = Vec::new();
    for i in 0..n {
        let f = &mut p.insts[i];
        let mut hs = Vec::new();
        for (at, d) in needs[i].iter().enumerate() {
            f.locals.push(CTy::Int);
            let l = f.locals.len() - 1;
            f.params.insert(at, (l, false));
            hs.push((d.clone(), l));
        }
        f.n_captures += hs.len();
        hidden.push(hs);
    }
    p.hidden = hidden;
    for i in 0..n {
        let key = p.insts[i].key.clone();
        let own_place = |v| own(&key, v);
        let rw = Rw {
            hidden: &p.hidden,
            index: &p.index,
            me: i,
            own: &own_place,
            no_source: std::cell::Cell::new(false),
        };
        let mut body = std::mem::take(&mut p.insts[i].body);
        rw.block(&mut body);
        p.insts[i].body = body;
        if rw.no_source.get() {
            p.errors.push(Msg::internal(
                "a domain's size is used in a fn that neither declares it nor is handed it",
            ));
        }
    }
}

/// Where instance `key` can read a domain's value without being handed it.
fn own_place(
    doms: &BTreeMap<DomId, Dom>,
    rows: &[GlobalRow],
    key: &FuncKey,
    v: DomValue,
) -> Option<Place> {
    use cpl_next_ir::whole::VarRef;
    let (DomValue::Len(d) | DomValue::Lo(d)) = &v;
    let dom = &doms[d];
    let var = match v {
        DomValue::Len(_) => dom.len,
        DomValue::Lo(_) => dom.lo,
    };
    match (var, key, dom.owner) {
        (VarRef::Global(g), FuncKey::Main | FuncKey::Case, None) => Some(Place::Global(g)),
        // A top-level domain of the file is one shared variable. One inside a block is not: a loop makes a new one.
        (VarRef::Global(g), _, None) if rows.get(g).is_some_and(|x| x.top) => {
            Some(Place::Global(g))
        }
        (VarRef::Local(l), FuncKey::Decl(k), Some(o)) if *k == o => Some(Place::Local(l)),
        _ => None,
    }
}

struct Rw<'a> {
    hidden: &'a [Vec<(DomValue, usize)>],
    index: &'a HashMap<InstKey, usize>,
    me: usize,
    own: &'a dyn Fn(DomValue) -> Option<Place>,
    /// Set when a size is asked for and neither handed in nor declared here.
    no_source: std::cell::Cell<bool>,
}
impl Rw<'_> {
    fn size(&self, d: DomValue) -> Expr<CTy> {
        let place = match self.hidden[self.me].iter().find(|(x, _)| *x == d) {
            Some((_, l)) => Some(Place::Local(*l)),
            None => (self.own)(d),
        };
        let kind = place.map(EK::Copy).unwrap_or_else(|| {
            self.no_source.set(true);
            EK::Int(0)
        });
        Expr {
            site: 0,
            kind,
            ty: CTy::Int,
        }
    }
    fn handed(&self, j: usize) -> Vec<Expr<CTy>> {
        self.hidden[j]
            .iter()
            .map(|(d, _)| self.size(d.clone()))
            .collect()
    }
    fn ex(&self, e: &mut Expr<CTy>) {
        let ty = e.ty.clone();
        match &mut e.kind {
            EK::DomLen(CTy::Dom(d)) => *e = self.size(DomValue::Len(d.clone())),
            EK::DomLo(CTy::Dom(d)) => *e = self.size(DomValue::Lo(d.clone())),
            // A type that is not a domain is its own integers.
            EK::DomLo(_) => e.kind = EK::Int(0),
            EK::MakeStruct(xs) => xs.iter_mut().for_each(|x| self.ex(x)),
            EK::MakeClosure(xs) => {
                xs.iter_mut().for_each(|x| self.ex(x));
                if let CTy::Clo(k) = &ty {
                    let mut all = self.handed(self.index[&**k]);
                    all.append(xs);
                    *xs = all;
                }
            }
            EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => self.ex(x),
            EK::Intr(_, args, _) => args.iter_mut().for_each(|a| {
                if let Arg::Value(v) = a {
                    self.ex(v)
                }
            }),
            EK::Call(t, args, _) => {
                args.iter_mut().for_each(|a| {
                    if let Arg::Value(v) = a {
                        self.ex(v)
                    }
                });
                if let Target::Inst(j) = t {
                    let mut all: Vec<Arg<CTy>> =
                        self.handed(*j).into_iter().map(Arg::Value).collect();
                    all.append(args);
                    *args = all;
                }
            }
            EK::CallValue(c, args, _) => {
                self.ex(c);
                args.iter_mut().for_each(|a| {
                    if let Arg::Value(v) = a {
                        self.ex(v)
                    }
                });
            }
            _ => {}
        }
    }
    /// Only the calls in event points'.
    fn events(&self, b: &mut [Stmt<CTy>]) {
        for s in b {
            match s {
                Stmt::Event(ev) => ev.vals.iter_mut().for_each(|x| self.ex(x)),
                Stmt::If(_, a, b2) | Stmt::Loop(a, b2, _) => {
                    self.events(a);
                    self.events(b2);
                }
                Stmt::Switch(_, arms) => arms.iter_mut().for_each(|a| self.events(a)),
                Stmt::Region { body, .. } => self.events(body),
                _ => {}
            }
        }
    }
    fn block(&self, b: &mut [Stmt<CTy>]) {
        for s in b {
            match s {
                Stmt::Let(_, e) | Stmt::Assign(_, e) | Stmt::Expr(e) | Stmt::Return(Some(e)) => {
                    self.ex(e)
                }
                Stmt::Check { cond, .. } => self.ex(cond),
                Stmt::If(c, a, b2) => {
                    self.ex(c);
                    self.block(a);
                    self.block(b2);
                }
                Stmt::Loop(a, b2, _) => {
                    self.block(a);
                    self.block(b2);
                }
                Stmt::Switch(c, arms) => {
                    self.ex(c);
                    arms.iter_mut().for_each(|a| self.block(a));
                }
                Stmt::Yield(e) => self.ex(e),
                Stmt::Region {
                    target, args, body, ..
                } => {
                    args.iter_mut().for_each(|a| {
                        if let Arg::Value(v) = a {
                            self.ex(v)
                        }
                    });
                    if let Target::Inst(j) = target {
                        let mut all: Vec<Arg<CTy>> =
                            self.handed(*j).into_iter().map(Arg::Value).collect();
                        all.append(args);
                        *args = all;
                    }
                    self.block(body);
                }
                _ => {}
            }
        }
    }
}

/// Hands each event call `events::add_events` placed the domain sizes its instance takes, as
/// `thread_values` hands every other call.
pub(crate) fn hand_events(p: &mut Program) {
    let (doms, rows) = (p.domains.clone(), p.global_rows.clone());
    for i in 0..p.insts.len() {
        let key = p.insts[i].key.clone();
        let own_place = |v| own_place(&doms, &rows, &key, v);
        let rw = Rw {
            hidden: &p.hidden,
            index: &p.index,
            me: i,
            own: &own_place,
            no_source: std::cell::Cell::new(false),
        };
        rw.events(&mut p.insts[i].body);
        if rw.no_source.get() {
            p.errors.push(Msg::internal(
                "a domain's size an event shows is used in a fn that neither declares it nor is handed it",
            ));
        }
    }
}

/// Whether a type a fn's parameter is written as, in the fn's type parameters, is `t`: binds them.
fn fit_cty(p: &Ty, t: &CTy, binds: &mut [Option<CTy>]) -> bool {
    match (p, t) {
        (Ty::Param(i), _) => match &binds[*i] {
            // A range's values are `Int`s: `List<0..=9>`'s `T` meets `ListLiteral<Int>`.
            Some(b) => {
                b == t
                    || [b, t]
                        .iter()
                        .all(|x| matches!(x, CTy::Int | CTy::Range(..) | CTy::RangeTo(..)))
            }
            None => {
                binds[*i] = Some(t.clone());
                true
            }
        },
        (t, CTy::Int | CTy::Range(..) | CTy::RangeTo(..)) if *t == Ty::Int || t.is_int_range() => {
            true
        }
        (Ty::Bool, CTy::Bool)
        | (Ty::Char, CTy::Char)
        | (Ty::U64, CTy::U64)
        | (Ty::I128, CTy::I128)
        | (Ty::F64, CTy::F64)
        | (Ty::Unit, CTy::Unit) => true,
        (Ty::Raw(a), CTy::Raw(b)) | (Ty::Ref(a), CTy::Ref(b)) => fit_cty(a, b, binds),
        (Ty::Struct(d1, a, _), CTy::Struct(d2, b, _)) => {
            d1 == d2 && a.len() == b.len() && a.iter().zip(b).all(|(x, y)| fit_cty(x, y, binds))
        }
        (Ty::Clo(c), CTy::Clo(k)) => {
            matches!(&**c, CloRef::Item(f) if k.func.decl() == Some(f.decl))
        }
        // A fn value's own types, which the checker gave every closure in its set.
        (Ty::Fn(ps, r, _), CTy::Fn(cps, cr, _)) => {
            ps.len() == cps.len()
                && ps.iter().zip(cps).all(|(p, c)| fit_cty(p, c, binds))
                && fit_cty(r, cr, binds)
        }
        (Ty::AnyRange(i), CTy::Range(..) | CTy::RangeTo(..)) => fit_cty(&Ty::Param(*i), t, binds),
        // A lent slot reads as the value it points at.
        (_, CTy::Lent(t)) => fit_cty(p, t, binds),
        _ => false,
    }
}

/// The sets a value of type `c` holds where `t`, a fn's declared result, has its result slots.
fn ret_sets_in(t: &Ty, c: &CTy, out: &mut [Option<CSet>]) {
    let mut put = |s: &SetTy, cs: &CSet| {
        if let SetTy::RetSlot(k) = s {
            if let Some(o) = out.get_mut(*k) {
                *o = Some(cs.clone());
            }
        }
    };
    match (t, c) {
        (Ty::Fn(_, _, s), CTy::Fn(_, _, cs)) => put(s, cs),
        (Ty::Struct(_, ts, ss), CTy::Struct(_, cs, css)) => {
            ss.iter().zip(css).for_each(|(s, cs)| put(s, cs));
            for (t, c) in ts.iter().zip(cs) {
                ret_sets_in(t, c, out);
            }
        }
        (Ty::Raw(t), CTy::Raw(c)) | (Ty::Ref(t), CTy::Ref(c)) => ret_sets_in(t, c, out),
        (t, CTy::Lent(c)) => ret_sets_in(t, c, out),
        _ => {}
    }
}

/// The set parameters some types name, and each lambda's set arguments among them, which count
/// only where that lambda names them (`Link::params_named`).
#[derive(Default)]
struct Named<'t> {
    sets: BTreeSet<usize>,
    lambdas: Vec<(LambdaId, &'t [SetTy])>,
}
impl<'t> Named<'t> {
    fn ty(&mut self, t: &'t Ty) {
        match t {
            Ty::Struct(_, ts, ss) => {
                ts.iter().for_each(|t| self.ty(t));
                ss.iter().for_each(|s| self.set(s));
            }
            Ty::Fn(ps, r, s) => {
                ps.iter().chain([&**r]).for_each(|t| self.ty(t));
                self.set(s);
            }
            Ty::Raw(t)
            | Ty::Ref(t)
            | Ty::Lent(t)
            | Ty::Mut(t)
            | Ty::RangeTo(t, ..)
            | Ty::Field(t, _) => self.ty(t),
            Ty::Clo(c) => self.clo(c),
            Ty::Int
            | Ty::Range(..)
            | Ty::RangeOf(_)
            | Ty::AnyRange(_)
            | Ty::Bool
            | Ty::Char
            | Ty::U64
            | Ty::I128
            | Ty::F64
            | Ty::Unit
            | Ty::Param(_)
            | Ty::Dom(_)
            | Ty::Var(_)
            | Ty::RangeEnds { .. }
            | Ty::Const(_)
            | Ty::Error => {}
        }
    }
    fn set(&mut self, s: &'t SetTy) {
        match s {
            SetTy::Param(i) => {
                self.sets.insert(*i);
            }
            SetTy::Closed(ms) => {
                for m in ms {
                    match m {
                        Member::Clo(c) => self.clo(c),
                        Member::Sub(s) => self.set(s),
                    }
                }
            }
            SetTy::Var(_) | SetTy::AddedAt(_) | SetTy::RetSlot(_) | SetTy::Global(..) => {}
        }
    }
    fn clo(&mut self, c: &'t CloRef) {
        match c {
            CloRef::Item(f) => {
                f.targs.iter().for_each(|t| self.ty(t));
                f.sets.iter().for_each(|s| self.set(s));
            }
            CloRef::Lambda(id, ts, ss) => {
                ts.iter().for_each(|t| self.ty(t));
                self.lambdas.push((*id, ss));
            }
        }
    }
}
