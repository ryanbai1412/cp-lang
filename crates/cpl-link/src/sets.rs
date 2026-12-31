//! Closure sets (contract 5, ir.md 2b): a set is the closures it holds, from its instance's key
//! and the bodies that key reaches, with no job.
use super::*;

/// What a closed fn's set (`own`) or a callee's added set is made of, under its key.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Of {
    /// A callee's: its sets are its key's, and those for its result what it adds there.
    Callee,
    /// A closed fn nothing calls: every set is what its own body puts there.
    Own,
}

/// A fixpoint being solved (`Linker::fix`): how many closure keys deep it began, and
/// whether a key that deep or deeper read it: the set holds itself.
pub(super) struct Solving {
    at: Pend,
    nest: usize,
    held: bool,
}

/// What link grows to a least fixpoint: a key's sets, or what a call adds under the env
/// it is read in.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Pend {
    Grow(InstKey, Of),
    Call(AddedId, Vec<CTy>, Vec<CSet>, Option<FnId>),
    Global(usize, usize),
}

const SELF_HOLDING: &str =
    "link grew a closure set that holds itself; the checker rejects a value that holds itself";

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
        let mut v = self.fix(Pend::Global(g, k), 1, &mut |l: &mut Self| {
            let top = Env {
                checks: l.v.checks,
                targs: &[],
                sets: &[],
                own: None,
            };
            let put = l.cache.taken.adds.global_set(GlobalId(g), k);
            vec![put.map_or_else(CSet::new, |t| l.set(&t, &top))]
        });
        v.pop().unwrap_or_default()
    }
    /// What the callee of call `c` adds to the set it is passed there. A call may pass on what
    /// it adds (a search's callback set): its arguments read their own call's guess, grown
    /// from empty until it holds all of it.
    fn added_at(&mut self, c: AddedId, env: &Env) -> CSet {
        let at = Pend::Call(c, env.targs.to_vec(), env.sets.to_vec(), env.own);
        let mut v = self.fix(at, 1, &mut |l: &mut Self| vec![l.added_once(c, env)]);
        v.pop().unwrap_or_default()
    }
    fn added_once(&mut self, c: AddedId, env: &Env) -> CSet {
        let Some((f, slot)) = self.cache.taken.adds.added_at(c) else {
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
        if let Some(s) = self.adds(decl, slot) {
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
        let (st, args) = f.targs.split_first()?;
        let method = self.v.decls.method_name(tr, f.decl)?;
        let mut k = self.trait_key(&tr, args, &method, st, env)?;
        self.in_copy(&mut k, Some(f.decl), f.ctx);
        let base = self.v.decls.n_sets(f.decl).min(f.sets.len());
        // The picked fn's own sets are its impl's, then the trait fn's own as the call passes
        // them, then the caller's for its result.
        let own = k.func.decl().map_or(0, |g| self.v.decls.n_sets(g));
        k.sets.resize(own.saturating_sub(base), CSet::default());
        let params: Vec<CSet> = f.sets[..base].iter().map(|s| self.set(s, env)).collect();
        k.sets.extend(params);
        Some(k)
    }
    /// Every set of `k` as its body grows them: for a callee, what it adds to each of its sets
    /// and its result's; for a closed fn, what its own body puts in each. The least fixpoint
    /// from empty, over the keys it reaches back to; a set that holds itself is an error.
    fn grown(&mut self, k: &InstKey, of: Of) -> Vec<CSet> {
        let Some(decl) = k.func.decl() else {
            return Vec::new();
        };
        let n = self.v.decls.n_sets(decl) + self.v.decls.n_ret_sets(decl);
        let at = Pend::Grow(k.clone(), of);
        self.fix(at.clone(), n, &mut |l: &mut Self| {
            let was = l.answer(&at, n);
            let mut sets = match of {
                Of::Callee => k.sets.clone(),
                Of::Own => Vec::new(),
            };
            let given = sets.len().min(n);
            sets.extend(was[given..].iter().cloned());
            let env = Env {
                checks: l.v.checks,
                targs: &k.targs,
                sets: &sets,
                own: None,
            };
            (0..n)
                .map(|slot| match l.adds(decl, slot) {
                    Some(t) => l.set(&t, &env),
                    None => CSet::default(),
                })
                .collect()
        })
    }
    /// The fixpoint of `step` for `at`, from `n` empty sets, solved top-down: each answer
    /// notes the answers that read it, and when it grows only those are solved again, when
    /// next read. A cycle reads its own answer so far and is iterated where it changes. A set
    /// that holds itself is an error.
    fn fix(
        &mut self,
        at: Pend,
        n: usize,
        step: &mut dyn FnMut(&mut Self) -> Vec<CSet>,
    ) -> Vec<CSet> {
        if let Some(r) = self.making.solving.last() {
            let r = r.at.clone();
            self.cache.readers.entry(at.clone()).or_default().insert(r);
        }
        if let Some(d) = self.making.solving.iter().position(|s| s.at == at) {
            let nest = self.making.nest;
            let s = &mut self.making.solving[d];
            s.held |= nest > s.nest;
            return self.answer(&at, n);
        }
        if self.cache.settled.contains(&at) {
            return self.answer(&at, n);
        }
        self.making.solving.push(Solving {
            at: at.clone(),
            nest: self.making.nest,
            held: false,
        });
        loop {
            self.cache.settled.insert(at.clone());
            let was = self.answer(&at, n);
            let of = match &at {
                Pend::Grow(..) => "grow",
                Pend::Call(..) => "call",
                Pend::Global(..) => "global",
            };
            let log = self.v.bodies.log();
            cpl_base::ev!(log, Link, Trace, "sets.step", of = of);
            let now = step(self);
            if now == was {
                // A read answer that grew while `step` ran unsettled this one: once more.
                match self.cache.settled.contains(&at) {
                    true => break,
                    false => continue,
                }
            }
            // Read inside a closure key it holds, a set that grows to hold what it held is
            // one that holds itself; one that only grew around its own key converges.
            let held = self.making.solving.last().is_some_and(|s| s.held);
            let holds_itself = held && (holds(&now, &was) || depth(&now) > DEEPEST);
            self.cache.grown.insert(at.clone(), now);
            self.unsettle(&at);
            if holds_itself {
                self.errors.push(Msg::internal(SELF_HOLDING.to_string()));
                self.cache.settled.insert(at.clone());
                break;
            }
        }
        self.making.solving.pop();
        self.answer(&at, n)
    }
    /// `at`'s answer so far: `n` empty sets before its first.
    fn answer(&self, at: &Pend, n: usize) -> Vec<CSet> {
        (self.cache.grown.get(at).cloned()).unwrap_or_else(|| vec![CSet::default(); n])
    }
    /// `at` grew: every answer that read it, and those that read them, is solved again.
    fn unsettle(&mut self, at: &Pend) {
        let mut work = vec![at.clone()];
        while let Some(x) = work.pop() {
            for r in self.cache.readers.remove(&x).unwrap_or_default() {
                if self.cache.settled.remove(&r) {
                    work.push(r);
                }
            }
        }
    }
    /// A closed fn's sets: what its own body puts in each.
    pub(super) fn own_sets(&mut self, f: FnId) -> Vec<CSet> {
        self.grown(&own_key(f, self.v.checks), Of::Own)
    }
    /// Every closure a set in the instances, their keys or the globals can hold is an
    /// instance too: a value of the set may be any of them. They are numbered in the
    /// language's order, never their ids'.
    pub(super) fn intern_members(&mut self, insts: &[Func<CTy>]) {
        let mut sets = BTreeSet::new();
        for k in &self.table.keys {
            sets_in_key(k, &mut sets);
        }
        for f in insts {
            f.locals.iter().for_each(|t| sets_in(t, &mut sets));
        }
        self.globals
            .types
            .iter()
            .for_each(|t| sets_in(t, &mut sets));
        for parts in self.cache.shapes.structs.values() {
            parts.iter().for_each(|t| sets_in(t, &mut sets));
        }
        let mut held: Vec<InstKey> = sets.into_iter().flatten().collect();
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

/// Every set in `t`, and in the keys inside it.
fn sets_in(t: &CTy, out: &mut BTreeSet<CSet>) {
    match t {
        CTy::Raw(e) | CTy::Ref(e) | CTy::Lent(e) | CTy::RangeTo(e, ..) => sets_in(e, out),
        CTy::Struct(_, ts, ss) => {
            ts.iter().for_each(|t| sets_in(t, out));
            ss.iter().for_each(|s| set_in(s, out));
        }
        CTy::Fn(ps, r, s) => {
            ps.iter().chain([&**r]).for_each(|t| sets_in(t, out));
            set_in(s, out);
        }
        CTy::Clo(k) => sets_in_key(k, out),
        _ => {}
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
    let mut inside = BTreeSet::new();
    now.iter()
        .flatten()
        .for_each(|k| sets_in_key(k, &mut inside));
    was.iter().any(|w| !w.is_empty() && inside.contains(w))
}
fn sets_in_key(k: &InstKey, out: &mut BTreeSet<CSet>) {
    k.targs.iter().for_each(|t| sets_in(t, out));
    k.sets.iter().for_each(|s| set_in(s, out));
}
fn set_in(s: &CSet, out: &mut BTreeSet<CSet>) {
    if out.insert(s.clone()) {
        s.iter().for_each(|k| sets_in_key(k, out));
    }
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
