//! Closure sets (contract 5): each grown set at its least fixpoint, and a set that would hold a
//! closure keyed by itself found when first met.
use super::*;

/// A set grown to a fixpoint: what call `c` adds under one instance's values (or under a closed
/// fn's own grown sets), a global's, or a closed fn's own.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) enum Grown {
    Added(AddedId, Vec<CTy>, Vec<CSet>, Option<FnId>),
    Global(usize, usize),
    Own(FnId, usize),
}

/// A [`Grown`] by the order it was first met: the fixpoint's graph compares and hashes these,
/// not the keys inside each `Grown` (contract 5's sets get deep).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub(super) struct GrownId(u32);

impl GrownId {
    fn ix(self) -> usize {
        self.0 as usize
    }
}

/// The fixpoint's graph, by [`GrownId`]: each id's grown set; the set once first grown; the
/// sets that read it, in the order they first read it; the sets to grow again, each once; and
/// whether a set was found to hold itself, after which no set grows again.
#[derive(Default)]
pub(super) struct Fixpoint {
    grown: Vec<Grown>,
    ids: std::collections::HashMap<Grown, GrownId>,
    added: Vec<Option<Added>>,
    readers: Vec<Vec<GrownId>>,
    stale: std::collections::VecDeque<GrownId>,
    queued: Vec<bool>,
    pub(super) held_itself: bool,
}

/// A grown set: what it holds so far, the grown sets it read and how, and the reads its
/// callee's arguments came from, kept to grow it again.
pub(super) struct Added {
    set: BTreeSet<InstKey>,
    reads: Vec<(GrownId, Read)>,
    deps: Vec<Vec<(GrownId, Read)>>,
    targ_deps: Vec<(GrownId, Read)>,
}

/// How a grown set reads another: as its own members, inside a key or a type it holds, or only
/// to find a callee (its value reaches nothing held).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum Read {
    Members,
    Inside,
    Lookup,
}

/// A set being grown: its reads so far, and the reads into keys and callees open when it began.
pub(super) struct Frame {
    reads: Vec<(GrownId, Read)>,
    nest: usize,
    lookup: usize,
}

/// A callee's instance, with the grown sets each set argument and its type arguments were read
/// from.
struct Callee {
    key: InstKey,
    deps: Vec<Vec<(GrownId, Read)>>,
    targ_deps: Vec<(GrownId, Read)>,
}

/// The reads of one callee argument being worked out, as `Frame`'s.
pub(super) struct Gather {
    reads: Vec<(GrownId, Read)>,
    nest: usize,
    lookup: usize,
}

/// The set reads open in a computation: the sets being grown, innermost last; the reads being
/// gathered for a callee's arguments; and how many reads into a key's or a type's sets, and
/// into a callee's key, are open.
#[derive(Default)]
pub(super) struct SetReads {
    pub(super) growing: Vec<Frame>,
    pub(super) gathering: Vec<Gather>,
    pub(super) nest: usize,
    pub(super) lookup: usize,
}

impl SetReads {
    /// A read of grown set `g`, held as `how` where it was read from: noted for the set being
    /// grown and for each callee argument being worked out, as the reads open since each began
    /// make it.
    pub(super) fn note(&mut self, g: GrownId, how: Read) {
        let (nest, lookup) = (self.nest, self.lookup);
        let read = |n: usize, l: usize, members: usize| {
            let at = match () {
                _ if lookup > l => Read::Lookup,
                _ if nest > n + members => Read::Inside,
                _ => Read::Members,
            };
            at.max(how)
        };
        if let Some(f) = self.growing.last_mut() {
            f.reads.push((g, read(f.nest, f.lookup, 0)));
        }
        // An argument's own members are read one key deep: its `set` opens one.
        for a in &mut self.gathering {
            a.reads.push((g, read(a.nest, a.lookup, 1)));
        }
    }
    /// A read of an argument the type arguments were worked out from: inside a type.
    pub(super) fn read_targs(&mut self, env: &Env) {
        for &(g, how) in env.targ_deps {
            self.note(g, how.max(Read::Inside));
        }
    }
    /// How many reads the set being grown has made so far.
    pub(super) fn reads_so_far(&self) -> usize {
        self.growing.last().map_or(0, |f| f.reads.len())
    }
    /// The reads made since `mark` built a closure that is never made: they find no closure
    /// held, only that there is none.
    pub(super) fn held_nothing(&mut self, mark: usize) {
        if let Some(f) = self.growing.last_mut() {
            f.reads[mark..].iter_mut().for_each(|r| r.1 = Read::Lookup);
        }
    }
}

const SELF_HOLDING: &str =
    "a closure's set holds a closure keyed by that same set, so its type would contain itself";

impl Linker<'_> {
    /// The closures a set holds, made into no instances. A read while sets are being grown is
    /// one inside a key or a type.
    pub(super) fn set_of(&mut self, s: &SetTy, env: &Env) -> CSet {
        let mut out = BTreeSet::new();
        let inner = usize::from(!self.making.reads.growing.is_empty());
        self.making.reads.nest += inner;
        self.set_into(s, env, &mut out);
        self.making.reads.nest -= inner;
        let mut v: CSet = out.into_iter().collect();
        cpl_ir::order::sort_in(&mut v, self.v.decls);
        v
    }
    /// The closures a set holds, for this instance. Sorted, so the same set is the same type everywhere.
    /// Only the outermost read makes instances: one inside an added set may be under sets that
    /// have not grown to their fixpoint yet.
    pub(super) fn set(&mut self, s: &SetTy, env: &Env) -> CSet {
        let v = self.set_of(s, env);
        if self.making.reads.growing.is_empty() {
            for k in &v {
                self.intern(k.clone());
            }
        }
        v
    }
    /// A set a call adds to, a global's or a closed fn's own, at its least fixpoint. A set is
    /// grown when first met, from what the sets it reads hold so far (one still being grown
    /// holds what it held), and grown again whenever one of those changes, until none does.
    /// The outermost read waits for that, so it reads the fixpoint.
    fn grow(&mut self, at: Grown, env: &Env, out: &mut BTreeSet<InstKey>) {
        if self.cache.fix.held_itself {
            return;
        }
        let at = self.grown_id(at);
        if self.cache.fix.added[at.ix()].is_none() {
            self.cache.fix.added[at.ix()] = Some(Added {
                set: BTreeSet::new(),
                reads: Vec::new(),
                deps: env.deps.to_vec(),
                targ_deps: env.targ_deps.to_vec(),
            });
            self.grow_once(at, env);
        }
        if self.making.reads.growing.is_empty() {
            self.settle();
        }
        self.making.reads.note(at, Read::Members);
        if let Some(a) = &self.cache.fix.added[at.ix()] {
            out.extend(a.set.iter().cloned());
        }
    }
    /// `g`'s id, the next one when it is first met.
    fn grown_id(&mut self, g: Grown) -> GrownId {
        let f = &mut self.cache.fix;
        if let Some(id) = f.ids.get(&g) {
            return *id;
        }
        let id = GrownId(u32::try_from(f.grown.len()).expect("under 2^32 grown sets"));
        f.grown.push(g.clone());
        f.ids.insert(g, id);
        f.added.push(None);
        f.readers.push(Vec::new());
        f.queued.push(false);
        id
    }
    /// Grows the stale sets again until none is; a set queued twice is grown once.
    fn settle(&mut self) {
        while let Some(at) = self.cache.fix.stale.pop_front() {
            self.cache.fix.queued[at.ix()] = false;
            if self.cache.fix.held_itself {
                self.cache.fix.stale.clear();
                self.cache.fix.queued.fill(false);
                return;
            }
            let Some(a) = &self.cache.fix.added[at.ix()] else {
                continue;
            };
            let (deps, targ_deps) = (a.deps.clone(), a.targ_deps.clone());
            let (targs, sets, own) = match &self.cache.fix.grown[at.ix()] {
                Grown::Added(_, ts, ss, own) => (ts.clone(), ss.clone(), *own),
                Grown::Global(..) => (Vec::new(), Vec::new(), None),
                Grown::Own(f, _) => (Vec::new(), Vec::new(), Some(*f)),
            };
            let env = Env {
                targs: &targs,
                sets: &sets,
                own,
                deps: &deps,
                targ_deps: &targ_deps,
            };
            self.grow_once(at, &env);
        }
    }
    /// One growing of `at` from what the sets it reads hold now. When it changes, those that
    /// read it go stale. A set that reaches itself through what it holds, once inside a key or
    /// a type, would hold a closure keyed by itself (contract 5's closed list).
    fn grow_once(&mut self, at: GrownId, env: &Env) {
        self.making.reads.growing.push(Frame {
            reads: Vec::new(),
            nest: self.making.reads.nest,
            lookup: self.making.reads.lookup,
        });
        let mut got = BTreeSet::new();
        let head = match &self.cache.fix.grown[at.ix()] {
            Grown::Added(c, ..) => Grown::Added(*c, Vec::new(), Vec::new(), None),
            g => g.clone(),
        };
        match &head {
            Grown::Added(c, ..) => self.added_by(*c, env, &mut got),
            // A global is the top level's: what the program puts in it names no fn's parameters.
            Grown::Global(g, k) => {
                let set = self.cache.taken.adds.global_set(GlobalId(*g), *k);
                if let Some(s) = set {
                    let top = Env {
                        targs: &[],
                        sets: &[],
                        own: None,
                        deps: &[],
                        targ_deps: &[],
                    };
                    self.set_into(&s, &top, &mut got);
                }
            }
            Grown::Own(f, slot) => {
                if let Some(s) = self.adds(*f, *slot) {
                    self.set_into(&s, env, &mut got);
                }
            }
        }
        let Some(Frame { mut reads, .. }) = self.making.reads.growing.pop() else {
            return;
        };
        let mut met = std::collections::BTreeSet::new();
        reads.retain(|r| met.insert(*r));
        let Some(a) = self.cache.fix.added[at.ix()].as_mut() else {
            return;
        };
        let old = std::mem::replace(&mut a.reads, reads.clone());
        let changed = a.set != got;
        a.set = got;
        let Fixpoint {
            readers,
            stale,
            queued,
            ..
        } = &mut self.cache.fix;
        for (g, _) in old {
            readers[g.ix()].retain(|x| *x != at);
        }
        for (g, _) in &reads {
            let r = &mut readers[g.ix()];
            if !r.contains(&at) {
                r.push(at);
            }
        }
        if changed {
            for r in &readers[at.ix()] {
                if !std::mem::replace(&mut queued[r.ix()], true) {
                    stale.push_back(*r);
                }
            }
        }
        if self.holds_itself(at) {
            self.cache.fix.held_itself = true;
            self.errors.push(Msg::internal(SELF_HOLDING.to_string()));
        }
    }
    /// Whether `at` reaches itself through what grown sets hold, once inside a key or a type.
    fn holds_itself(&self, at: GrownId) -> bool {
        let mut seen = std::collections::BTreeSet::new();
        let mut todo = vec![(at, false)];
        while let Some((g, inside)) = todo.pop() {
            let reads = self.cache.fix.added[g.ix()]
                .as_ref()
                .map_or(&[][..], |a| &a.reads[..]);
            for &(h, how) in reads {
                let inside = match how {
                    Read::Lookup => continue,
                    Read::Inside => true,
                    Read::Members => inside,
                };
                if h == at && inside {
                    return true;
                }
                if seen.insert((h, inside)) {
                    todo.push((h, inside));
                }
            }
        }
        false
    }
    /// `f`'s value, with the grown sets its evaluation read.
    fn gather<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> (T, Vec<(GrownId, Read)>) {
        self.making.reads.gathering.push(Gather {
            reads: Vec::new(),
            nest: self.making.reads.nest,
            lookup: self.making.reads.lookup,
        });
        let v = f(self);
        let mut reads = self
            .making
            .reads
            .gathering
            .pop()
            .map_or_else(Vec::new, |g| g.reads);
        let mut met = std::collections::BTreeSet::new();
        reads.retain(|r| met.insert(*r));
        (v, reads)
    }
    /// The instance a call of `f` runs (for a trait's fn, the impl's fn the type picks), with
    /// the grown sets each of its set arguments and its type arguments were read from.
    fn callee_reads(&mut self, f: &FnRef, env: &Env) -> Option<Callee> {
        let set_reads = |l: &mut Self, ss: &[SetTy]| {
            let mut sets = Vec::new();
            let mut reads = Vec::new();
            for s in ss {
                let (v, r) = l.gather(|l| l.set(s, env));
                sets.push(v);
                reads.push(r);
            }
            (sets, reads)
        };
        match self.v.decls.trait_of(f.decl) {
            Some(tr) => {
                let (st, args) = f.targs.split_first()?;
                let method = self.v.decls.method_name(tr, f.decl)?;
                let (k, head) = self.gather(|l| l.trait_key(&tr, args, &method, st, env));
                let mut k = k?;
                self.in_copy(&mut k, Some(f.decl), f.ctx);
                let base = self.v.decls.n_sets(f.decl).min(f.sets.len());
                // The picked fn's own sets are its impl's, then the trait fn's own as the call
                // passes them, then the caller's for its result.
                let own = k.func.decl().map_or(0, |g| self.v.decls.n_sets(g));
                let impl_sets = own.saturating_sub(base);
                let (params, param_reads) = set_reads(self, &f.sets[..base]);
                k.sets.resize(impl_sets, CSet::default());
                k.sets.extend(params);
                let (ret, ret_reads) = set_reads(self, &f.sets[base..]);
                self.with_ret_sets(&mut k, ret);
                let reads = (0..k.sets.len())
                    .map(|j| match (j.checked_sub(impl_sets), j.checked_sub(own)) {
                        (None, _) => head.clone(),
                        (Some(i), None) => param_reads.get(i).cloned().unwrap_or_default(),
                        (_, Some(r)) => ret_reads.get(r).cloned().unwrap_or_default(),
                    })
                    .collect();
                Some(Callee {
                    key: k,
                    deps: reads,
                    targ_deps: head,
                })
            }
            _ => {
                let (targs, targ_reads) =
                    self.gather(|l| f.targs.iter().map(|t| l.targ(t, env)).collect());
                let (sets, reads) = set_reads(self, &f.sets);
                let func = match f.ctx {
                    0 => FuncKey::Decl(f.decl),
                    k => FuncKey::Ctx(f.decl, k),
                };
                Some(Callee {
                    key: self.per_instance(InstKey { func, targs, sets }),
                    deps: reads,
                    targ_deps: targ_reads,
                })
            }
        }
    }
    /// What the callee of call `c` adds to the set it is passed there, under `env`: its sets
    /// read as the caller's arguments they are.
    fn added_by(&mut self, c: AddedId, env: &Env, out: &mut BTreeSet<InstKey>) {
        let Some((f, slot)) = self.cache.taken.adds.added_at(c) else {
            return;
        };
        self.making.reads.lookup += 1;
        let found = self.callee_reads(&f, env);
        self.making.reads.lookup -= 1;
        let Some(Callee {
            key: k,
            deps,
            targ_deps,
        }) = found
        else {
            return;
        };
        let Some(decl) = k.func.decl() else {
            return;
        };
        // A trait's result slot is the impl's, after the impl's own sets.
        let base = self.v.decls.n_sets(f.decl);
        let slot = match decl != f.decl && slot >= base {
            true => self.v.decls.n_sets(decl) + slot - base,
            false => slot,
        };
        if let Some(s) = self.adds(decl, slot) {
            let inner = Env {
                targs: &k.targs,
                sets: &k.sets,
                own: None,
                deps: &deps,
                targ_deps: &targ_deps,
            };
            self.set_into(&s, &inner, out);
        }
    }
    pub(super) fn set_into(&mut self, s: &SetTy, env: &Env, out: &mut BTreeSet<InstKey>) {
        match s {
            SetTy::Param(i) => match env.own {
                Some(f) => self.grow(Grown::Own(f, *i), env, out),
                None => {
                    let set = env.sets.get(*i).cloned().unwrap_or_default();
                    // An argument that holds nothing yet still names what it is read from.
                    for &(g, how) in env.deps.get(*i).map_or(&[][..], |d| &d[..]) {
                        self.making.reads.note(g, how);
                    }
                    out.extend(set);
                }
            },
            SetTy::Closed(ms) => {
                for m in ms {
                    match m {
                        Member::Clo(c) => out.extend(self.clo(c, env)),
                        Member::Sub(s) => self.set_into(s, env, out),
                    }
                }
            }
            SetTy::AddedAt(c) => self.grow(
                Grown::Added(*c, env.targs.to_vec(), env.sets.to_vec(), env.own),
                env,
                out,
            ),
            SetTy::Global(g, k) => self.grow(Grown::Global(*g, *k), env, out),
            SetTy::RetSlot(_) => {}
            SetTy::Var(_) | SetTy::Open => {}
        }
    }
}
