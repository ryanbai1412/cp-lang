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

/// A fixpoint being grown (`Linker::fix`): its guess so far, and the count of answers
/// made when it began, so those made on its guess are known.
pub(super) struct Pending {
    at: Pend,
    guess: Vec<CSet>,
    from: u64,
    /// How many closure keys deep it began, and whether a key that deep or deeper read it:
    /// the set holds itself.
    nest: usize,
    held: bool,
}
/// An answer that read the guess of a fixpoint still growing, the outermost one it read,
/// and when it was made.
pub(super) struct Tentative {
    sets: Vec<CSet>,
    low: usize,
    made: u64,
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
                    let k = own_key(f);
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
            return Some(InstKey { func, targs, sets });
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
            let was = l.guess(&at);
            let mut sets = match of {
                Of::Callee => k.sets.clone(),
                Of::Own => Vec::new(),
            };
            let given = sets.len().min(n);
            sets.extend(was[given..].iter().cloned());
            let env = Env {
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
    /// The guess so far for `at`, which is growing.
    fn guess(&self, at: &Pend) -> Vec<CSet> {
        (self.making.pending.iter())
            .find(|p| p.at == *at)
            .map_or_else(Vec::new, |p| p.guess.clone())
    }
    /// The least fixpoint of `step` for `at`, from `n` empty sets. What `step` reads of a
    /// set still growing is its guess; an answer that read a guess from outside it is kept
    /// only until that guess grows, so each round of a cycle grows each of its sets once.
    /// A set that holds itself is an error.
    fn fix(
        &mut self,
        at: Pend,
        n: usize,
        step: &mut dyn FnMut(&mut Self) -> Vec<CSet>,
    ) -> Vec<CSet> {
        if let Some(v) = self.cache.grown.get(&at) {
            return v.clone();
        }
        if let Some(d) = self.making.pending.iter().position(|p| p.at == at) {
            self.read_inside(d);
            self.making.low = self.making.low.min(d);
            return self.making.pending[d].guess.clone();
        }
        if let Some(t) = self.making.tentative.get(&at) {
            let (low, sets) = (t.low, t.sets.clone());
            self.read_inside(low);
            self.making.low = self.making.low.min(low);
            return sets;
        }
        let me = self.making.pending.len();
        self.making.pending.push(Pending {
            at: at.clone(),
            guess: vec![CSet::default(); n],
            from: self.making.made,
            nest: self.making.nest,
            held: false,
        });
        let outer = std::mem::replace(&mut self.making.low, usize::MAX);
        let mut low = usize::MAX;
        let sets = loop {
            self.making.low = usize::MAX;
            let was = self.making.pending[me].guess.clone();
            let now = step(self);
            low = low.min(self.making.low);
            if now == was {
                break now;
            }
            if self.making.pending[me].held {
                self.errors.push(Msg::internal(SELF_HOLDING.to_string()));
                break now;
            }
            // What was grown on the old guess is stale.
            let from = self.making.pending[me].from;
            self.making.tentative.retain(|_, t| t.made <= from);
            self.making.pending[me].guess = now;
        };
        let from = self.making.pending.pop().map_or(0, |p| p.from);
        self.making.made += 1;
        let made = self.making.made;
        match low < me {
            true => {
                self.making.low = outer.min(low);
                let t = Tentative {
                    sets: sets.clone(),
                    low,
                    made,
                };
                self.making.tentative.insert(at, t);
            }
            false => {
                self.making.low = outer;
                // A cycle closed here: what grew inside it is its answer too.
                let done: Vec<Pend> = (self.making.tentative.iter())
                    .filter(|(_, t)| t.made > from)
                    .map(|(p, _)| p.clone())
                    .collect();
                for p in done {
                    if let Some(t) = self.making.tentative.remove(&p) {
                        self.cache.grown.insert(p, t.sets);
                    }
                }
                self.cache.grown.insert(at, sets.clone());
            }
        }
        sets
    }
    /// Fixpoint `d`'s guess is read here: inside a closure key it holds, it holds itself.
    fn read_inside(&mut self, d: usize) {
        if let Some(p) = self.making.pending.get_mut(d) {
            p.held |= self.making.nest > p.nest;
        }
    }
    /// A closed fn's sets: what its own body puts in each.
    pub(super) fn own_sets(&mut self, f: FnId) -> Vec<CSet> {
        self.grown(&own_key(f), Of::Own)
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
fn own_key(f: FnId) -> InstKey {
    InstKey {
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
