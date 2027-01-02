//! Closure sets (contract 5, ir.md 2b): a set is the closures it holds, from its instance's key
//! and the bodies that key reaches, with no job.
use super::*;

/// What a closed fn's set (`own`) or a callee's added set is made of, under its key.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Of {
    /// A callee's: its sets are its key's, and those for its result what it adds there.
    Callee,
    /// A closed fn nothing calls: every set is what its own body puts there.
    Own,
}

/// What link grows to a least fixpoint: a key's sets, or what a call adds under the env
/// it is read in.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Pend {
    Grow(InstKey, Of),
    Call(AddedId, Vec<CTy>, Vec<CSet>, Option<FnId>),
    Global(usize, usize),
}

impl Pend {
    /// The types its key names: its type arguments and its sets' members.
    fn tys(&self) -> Vec<CTy> {
        let (targs, sets) = match self {
            Pend::Grow(k, _) => (&k.targs[..], &k.sets[..]),
            Pend::Call(_, targs, sets, _) => (&targs[..], &sets[..]),
            Pend::Global(..) => return Vec::new(),
        };
        crate::doms::key_tys(targs, sets)
    }
}

impl cpl_base::show::Show for Pend {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.field("at", cpl_base::log::Val::Text(format!("{self:?}")));
    }
}

/// A `Pend`'s answer: its sets, and whether one holds itself, which ends its growing.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Grown {
    pub sets: Vec<CSet>,
    pub holds_itself: bool,
    /// Whether growing them read a body its home lacks (`Made::reads_job`).
    pub reads_job: bool,
}

impl cpl_base::show::Show for Grown {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("sets", self.sets.len());
        out.field("holds_itself", cpl_base::log::Val::Bool(self.holds_itself));
        out.field("reads_job", cpl_base::log::Val::Bool(self.reads_job));
    }
}

/// One round of `at`'s answer, inside the `grown` answer that keys it: what its body adds
/// to each set, from its answer so far, which reading itself gives (empty before its first).
/// A set read inside a closure key it holds that grows to hold what it held, or that nests
/// past `DEEPEST`, holds itself.
pub fn grow(v: Inputs, at: &Pend) -> Grown {
    let mut l = Linker::new(v);
    l.making.growing = Some(at.clone());
    {
        let of = match at {
            Pend::Grow(..) => "grow",
            Pend::Call(..) => "call",
            Pend::Global(..) => "global",
        };
        let log = l.v.bodies.log();
        cpl_base::ev!(log, Link, Trace, "sets.step", of = of);
    }
    l.take_doms(&at.tys());
    let was = l.v.bodies.grown(at);
    // A failed cycle must stay failed while its other members settle. Still read
    // its dependencies on the last round so an edit can invalidate the answer.
    let failed = was.holds_itself;
    l.cache.taken.reads_job |= was.reads_job;
    let was = was.sets;
    let now = match at {
        Pend::Grow(k, of) => l.grow_once(k, *of, &was),
        Pend::Call(c, targs, sets, own) => {
            let env = Env {
                checks: l.v.checks,
                targs,
                sets,
                own: *own,
            };
            vec![l.added_once(*c, &env)]
        }
        Pend::Global(g, k) => vec![l.global_once(*g, *k)],
    };
    let holds_itself = failed
        || l.making.self_holding
        || depth(&now) > DEEPEST
        || (l.making.held && holds(&now, &was));
    let sets = if holds_itself { was } else { now };
    let reads_job = l.cache.taken.reads_job;
    Grown {
        sets,
        holds_itself,
        reads_job,
    }
}

impl Linker<'_> {
    /// Set `s` under `env`: what it holds, a global's set by name.
    pub(super) fn set(&mut self, s: &SetTy, env: &Env) -> CSet {
        match s {
            SetTy::Param(i) => match env.own {
                Some(f) => {
                    let k = own_key(f, self.v.checks);
                    self.grown(&k, Of::Own).get(*i).cloned().unwrap_or_default()
                }
                None => env.sets.get(*i).cloned().unwrap_or_default(),
            },
            SetTy::Closed(ms) => {
                let mut parts = Vec::new();
                for m in ms {
                    match m {
                        Member::Clo(c) => {
                            // A closure's key is inside the set: a set it reads is held.
                            self.making.nest += 1;
                            let k = self.clo(c, env);
                            self.making.nest -= 1;
                            parts.extend(k.map(|k| vec![k]));
                        }
                        Member::Sub(s) => parts.push(self.set(s, env)),
                    }
                }
                self.union(parts)
            }
            SetTy::AddedAt(c) => self.added_at(*c, env),
            SetTy::Global(g, k) => self.global_set(*g, *k),
            SetTy::RetSlot(_) | SetTy::Var(_) | SetTy::Open => CSet::default(),
        }
    }
    /// The set holding what each of `sets` holds, sorted, so equal sets are one type.
    pub(super) fn union(&self, sets: impl IntoIterator<Item = CSet>) -> CSet {
        let held: BTreeSet<InstKey> = sets.into_iter().flatten().collect();
        let mut v: CSet = held.into_iter().collect();
        cpl_ir::order::sort_in(&mut v, self.v.decls);
        v
    }
    /// What global `g`'s `k`-th fn-value set holds: what the top level and any body put there.
    /// A global is the top level's, so it names no fn's parameters.
    fn global_set(&mut self, g: usize, k: usize) -> CSet {
        self.fix(Pend::Global(g, k)).pop().unwrap_or_default()
    }
    fn global_once(&mut self, g: usize, k: usize) -> CSet {
        let top = Env {
            checks: self.v.checks,
            targs: &[],
            sets: &[],
            own: None,
        };
        let put = self.v.globals.get(&(g, k)).cloned();
        put.map_or_else(CSet::new, |t| self.set(&t, &top))
    }
    /// What the callee of call `c` adds to the set it is passed there. A call may pass on what
    /// it adds (a search's callback set): its arguments read their own call's guess, grown
    /// from empty until it holds all of it.
    fn added_at(&mut self, c: AddedId, env: &Env) -> CSet {
        if self.adds_nothing(c) {
            return CSet::default();
        }
        let at = Pend::Call(c, env.targs.to_vec(), env.sets.to_vec(), env.own);
        self.fix(at).pop().unwrap_or_default()
    }

    /// Direct calls that only forward a set to each other add nothing to it:
    /// the least solution of a union with no source of members is empty.
    /// Follow the body's summaries before constructing a key for every caller.
    fn adds_nothing(&mut self, at: AddedId) -> bool {
        let mut pending = vec![at];
        let mut seen = BTreeSet::new();
        while let Some(c) = pending.pop() {
            if !seen.insert(c) {
                continue;
            }
            // Inspect summaries without taking these bodies as reached by the
            // caller. Normally only the growth query would read them.
            let owner = taken::group(c.owner, c.copy);
            let Some(body) = self.cache.taken.read(&self.v, &owner) else {
                return false;
            };
            let Some((f, slot)) = body.adds.calls.get(&c) else {
                return false;
            };
            // A trait call needs its concrete impl and that impl's slot numbers.
            if self.v.decls.trait_of(f.decl).is_some() {
                return false;
            }
            let func = taken::group(BodyOf::Fn(f.decl), f.ctx);
            let Some(callee) = self.cache.taken.read(&self.v, &func) else {
                return false;
            };
            match callee.adds.adds(f.decl, *slot) {
                None => {}
                Some(SetTy::AddedAt(next)) => pending.push(next),
                Some(SetTy::Closed(members)) => {
                    for member in members {
                        let Member::Sub(SetTy::AddedAt(next)) = member else {
                            return false;
                        };
                        pending.push(next);
                    }
                }
                Some(
                    SetTy::Param(_)
                    | SetTy::Global(..)
                    | SetTy::RetSlot(_)
                    | SetTy::Var(_)
                    | SetTy::Open,
                ) => return false,
            }
        }
        true
    }
    fn added_once(&mut self, c: AddedId, env: &Env) -> CSet {
        let Some((f, slot)) = self.cache.taken.added_at(&self.v, c) else {
            return CSet::default();
        };
        let Some(k) = self.callee(&f, env) else {
            return CSet::default();
        };
        let Some(decl) = k.func.decl() else {
            return CSet::default();
        };
        // A trait's result slot is the impl's, after the impl's own sets.
        let base = self.v.decls.n_sets(f.decl);
        let slot = match decl != f.decl && slot >= base {
            true => self.v.decls.n_sets(decl) + slot - base,
            false => slot,
        };
        let mut held = vec![(self.grown(&k, Of::Callee).get(slot).cloned()).unwrap_or_default()];
        // A set that holds the callee's result holds too what the caller passes for it.
        let own = self.v.decls.n_sets(decl);
        let mut rets = Vec::new();
        if let Some(s) = self.adds(&k.func, slot) {
            ret_params(&s, own, &mut rets);
        }
        for j in rets {
            if let Some(s) = f.sets.get(base + j - own) {
                held.push(self.set(s, env));
            }
        }
        self.union(held)
    }
    /// The instance a call of `f` runs, without the sets its caller passes for its result:
    /// those are what it adds there (for a trait's fn, the impl's fn the type picks).
    fn callee(&mut self, f: &FnRef, env: &Env) -> Option<InstKey> {
        let Some(tr) = self.v.decls.trait_of(f.decl) else {
            let n = self.v.decls.n_sets(f.decl).min(f.sets.len());
            let targs = f.targs.iter().map(|t| self.targ(t, env)).collect();
            let sets = f.sets[..n].iter().map(|s| self.set(s, env)).collect();
            let func = match f.ctx {
                0 => FuncKey::Decl(f.decl),
                k => FuncKey::Ctx(f.decl, k),
            };
            return Some(InstKey {
                func,
                targs,
                sets,
                checks: env.checks,
            });
        };
        let (self_ty, rest) = f.targs.split_first()?;
        let (method, arity) = self.v.decls.method_slot(tr, f.decl)?;
        let (args, targs) = rest.split_at_checked(arity)?;
        let own = self.v.decls.n_sets(f.decl).min(f.sets.len());
        let call = TraitCall {
            tr,
            method,
            decl: Some(f.decl),
            self_ty,
            args,
            targs,
            sets: &f.sets[..own],
            ctx: f.ctx,
        };
        self.trait_key(call, env)
    }
    /// Every set of `k` as its body grows them: for a callee, what it adds to each of its sets
    /// and its result's; for a closed fn, what its own body puts in each.
    fn grown(&mut self, k: &InstKey, of: Of) -> Vec<CSet> {
        match k.func.decl() {
            Some(_) => self.fix(Pend::Grow(k.clone(), of)),
            None => Vec::new(),
        }
    }
    /// One round of `k`'s sets from `was`, its answer so far: a callee's own sets are its
    /// key's, those for its result `was`'s.
    fn grow_once(&mut self, k: &InstKey, of: Of, was: &[CSet]) -> Vec<CSet> {
        let Some(decl) = k.func.decl() else {
            return Vec::new();
        };
        let n = self.v.decls.n_sets(decl) + self.v.decls.n_ret_sets(decl);
        let mut sets = match of {
            Of::Callee => k.sets.clone(),
            Of::Own => Vec::new(),
        };
        let given = sets.len().min(n);
        sets.extend((given..n).map(|i| was.get(i).cloned().unwrap_or_default()));
        let env = Env {
            checks: self.v.checks,
            targs: &k.targs,
            sets: &sets,
            own: None,
        };
        (0..n)
            .map(|slot| match self.adds(&k.func, slot) {
                Some(t) => self.set(&t, &env),
                None => CSet::default(),
            })
            .collect()
    }
    /// `at`'s sets as its `grown` answer settles them: the least fixpoint from empty over the
    /// answers it reaches back to. A set that holds itself is an error.
    fn fix(&mut self, at: Pend) -> Vec<CSet> {
        if self.making.nest > 0 && self.making.growing.as_ref() == Some(&at) {
            self.making.held = true;
        }
        let g = self.v.bodies.grown(&at);
        self.cache.taken.reads_job |= g.reads_job;
        if g.holds_itself && !self.making.self_holding {
            self.making.self_holding = true;
            if self.making.growing.is_none() {
                // The original function may share this slot. Point at the wrapper
                // with the deepest environment, where the nesting grows.
                let at = g
                    .sets
                    .iter()
                    .flatten()
                    .filter(|k| matches!(k.func, FuncKey::Lambda(_)))
                    .max_by_key(|k| depth(&k.sets))
                    .and_then(|k| self.body(&k.func)?.sites.get(1).cloned());
                self.growth.push(cpl_ir::prog::Growth::Capture { at });
            }
        }
        g.sets
    }
    /// A closed fn's sets: what its own body puts in each.
    pub(super) fn own_sets(&mut self, f: FnId) -> Vec<CSet> {
        self.grown(&own_key(f, self.v.checks), Of::Own)
    }
    /// Every closure a set in the instances, their keys or the globals can hold is an
    /// instance too: a value of the set may be any of them. They are numbered in the
    /// language's order, never their ids'.
    pub(super) fn intern_members(&mut self, insts: &[Func<CTy>]) {
        let mut nested = Nested::default();
        for k in &self.table.keys {
            nested.key(k);
        }
        for f in insts {
            f.locals.iter().for_each(|t| nested.ty(t));
        }
        self.globals.types.iter().for_each(|t| nested.ty(t));
        for parts in self.cache.shapes.structs.values() {
            parts.iter().for_each(|t| nested.ty(t));
        }
        let mut held: Vec<InstKey> = nested.sets.into_iter().flatten().cloned().collect();
        cpl_ir::order::sort_in(&mut held, self.v.decls);
        held.dedup();
        held.into_iter().for_each(|k| {
            self.intern(k);
        });
    }
}

/// The key a closed fn's own sets grow under.
fn own_key(f: FnId, checks: cpl_base::build::Checks) -> InstKey {
    InstKey {
        checks,
        func: FuncKey::Decl(f),
        targs: Vec::new(),
        sets: Vec::new(),
    }
}

/// A concrete closure type names a capture dependency even when it belongs
/// to no set. Only actual sets take part in set growth and member numbering.
#[derive(Default)]
struct Nested<'a> {
    sets: BTreeSet<&'a CSet>,
    closures: BTreeSet<&'a InstKey>,
}

impl<'a> Nested<'a> {
    fn ty(&mut self, t: &'a CTy) {
        match t {
            CTy::Raw(e) | CTy::Ref(e) | CTy::Lent(e) | CTy::RangeTo(e, ..) => self.ty(e),
            CTy::Struct(_, ts, ss) => {
                ts.all().iter().for_each(|t| self.ty(t));
                ss.iter().for_each(|s| self.set(s));
            }
            CTy::Fn(ps, r, s) => {
                ps.iter().chain([&**r]).for_each(|t| self.ty(t));
                self.set(s);
            }
            CTy::Clo(k) => self.closure(k),
            _ => {}
        }
    }

    fn key(&mut self, k: &'a InstKey) {
        k.targs.iter().for_each(|t| self.ty(t));
        k.sets.iter().for_each(|s| self.set(s));
    }

    fn set(&mut self, s: &'a CSet) {
        if self.sets.insert(s) {
            s.iter().for_each(|k| self.closure(k));
        }
    }

    fn closure(&mut self, k: &'a InstKey) {
        if self.closures.insert(k) {
            self.key(k);
        }
    }
}
/// How deep closure keys nest in sets: past `DEEPEST`, only a set that holds itself, which
/// grows a key deeper each round, reaches.
const DEEPEST: usize = 64;
fn depth(sets: &[CSet]) -> usize {
    (sets.iter().flatten())
        .map(|k| 1 + depth(&k.sets))
        .max()
        .unwrap_or(0)
}
/// Whether a key inside `now` holds one of the sets `was` holds: each answer of a set that
/// holds itself holds the one before it.
fn holds(now: &[CSet], was: &[CSet]) -> bool {
    let mut nested = Nested::default();
    now.iter().flatten().for_each(|k| nested.key(k));
    was.iter().any(|w| !w.is_empty() && nested.sets.contains(w))
}

/// The set parameters numbered `n` or more that `s` holds: its fn's result's.
fn ret_params(s: &SetTy, n: usize, out: &mut Vec<usize>) {
    match s {
        SetTy::Param(i) if *i >= n => out.push(*i),
        SetTy::Closed(ms) => ms.iter().for_each(|m| match m {
            Member::Sub(s) => ret_params(s, n, out),
            Member::Clo(_) => {}
        }),
        SetTy::Param(_)
        | SetTy::Var(_)
        | SetTy::Open
        | SetTy::AddedAt(_)
        | SetTy::RetSlot(_)
        | SetTy::Global(..) => {}
    }
}

impl crate::Made {
    /// The closures whose captures the ownership stage can read, even if it never calls them.
    pub fn members(&self, key: &InstKey) -> BTreeSet<InstKey> {
        let mut nested = Nested::default();
        nested.key(key);
        if let Some(i) = &self.inst {
            for t in i.func.locals.iter().chain([&i.func.ret]) {
                nested.ty(t);
            }
        }
        nested.closures.into_iter().cloned().collect()
    }
}
