//! The linker over the whole program: its phases, in order `new`, `seed`, `closed`,
//! `make_all` and `finish`, each instance made by `make_one` and numbered by `intern`.
use crate::{
    closed_fn, finite, fit_cty, item_value, selfless, unlowered, value_only, values, Caches, Env,
    Globals, Inputs, Instance, Instances, Linker, Making, Roots, LIMIT,
};
use cpl_base::unbuilt::Unbuilt;
use cpl_ir::ir::{Func, FuncKey, GlobalRow, Place, Target};
use cpl_ir::order::Ordered;
use cpl_ir::prog::{CTy, InstKey, Program};
use cpl_ty::ty::{FnId, Ty};
use std::collections::{BTreeMap, BTreeSet};

/// What making one instance ends in: the instance, or a stop that ends all making.
enum Step {
    Made(Box<Func<CTy>>),
    Stop,
}

impl<'a> Linker<'a> {
    pub(crate) fn new(v: Inputs<'a>) -> Self {
        let top = v.bodies.top();
        Linker {
            v,
            cache: Caches::default(),
            table: Instances::default(),
            globals: Globals::new(&top.globals),
            top,
            made_per_decl: BTreeMap::new(),
            errors: Vec::new(),
            growth: Vec::new(),
            making: Making::new(),
        }
    }
    /// What the top level and every root body give sets and the domains they declare, before
    /// link reads any set: a body reached later can add to a global an earlier one reads. Then
    /// the globals' types, and `Main`'s number.
    pub(crate) fn seed(&mut self, roots: &Roots) -> usize {
        let (v, top) = (self.v, self.top.clone());
        self.cache.taken.ask(&FuncKey::Main);
        self.cache.taken.take(&v, &FuncKey::Main, &top);
        for k in &roots.fns {
            self.body(k);
        }
        self.type_globals(roots.globals.iter().map(|g| g.0));
        for k in self.making.take_callees() {
            self.intern(k);
        }
        self.intern(InstKey {
            checks: self.v.checks,
            func: FuncKey::Main,
            targs: vec![],
            sets: vec![],
        })
    }
    /// The types of the top level's globals `gs`, in order, with the shapes of their parts, so
    /// a field read through one follows the lent slots on its path (`place`).
    pub(crate) fn type_globals(&mut self, gs: impl Iterator<Item = usize>) {
        let none = Env {
            checks: self.v.checks,
            targs: &[],
            sets: &[],
            own: None,
        };
        let top = self.top.clone();
        self.globals.types = gs
            .map(|g| self.ty(&top.globals[g].ty, &none).unlent().clone())
            .collect();
    }
    /// Each root a run may start in besides main that has one instance (a closed fn), linked
    /// called or not. A root's body is the program's lowering or the one link asks for.
    pub(crate) fn closed(&mut self, roots: &Roots) {
        let d = self.v.decls;
        let mut closed: Vec<FuncKey> = (roots.called.iter())
            .filter(|k| self.body(k).is_some_and(|g| g.written))
            .filter(|k| matches!(k, FuncKey::Decl(f) if closed_fn(d, *f)))
            .cloned()
            .collect();
        closed.sort_by(|a, b| a.cmp_in(b, d));
        // Uncalled, a fn's sets are what its own body puts there, which may hold closures that
        // name those sets: grown from empty until they hold all of it.
        for func in closed {
            let FuncKey::Decl(f) = func else { continue };
            let sets = self.own_sets(f);
            self.intern(InstKey {
                checks: self.v.checks,
                func,
                targs: vec![],
                sets,
            });
        }
    }
    /// Every instance in number order; with events and nothing refused, the trace wave and
    /// the instances it asks for. The first stop ends it.
    pub(crate) fn make_all(&mut self, events: bool) -> Vec<Func<CTy>> {
        let mut insts = Vec::new();
        let mut traced = !events;
        loop {
            while insts.len() < self.table.keys.len() {
                while insts.len() < self.table.keys.len() {
                    match self.make_one(insts.len()) {
                        Step::Made(f) => insts.push(*f),
                        Step::Stop => return insts,
                    }
                }
                self.intern_members(&insts);
            }
            if traced || !self.errors.is_empty() || !self.growth.is_empty() {
                return insts;
            }
            traced = true;
            self.trace_instances(&insts);
        }
    }
    /// Instance `n`, or a stop: its key has no body, its decl has made too many, or it is a
    /// fn given its own domain.
    fn make_one(&mut self, n: usize) -> Step {
        let key = self.table.keys[n].clone();
        let Some(body) = self.body(&key.func) else {
            self.errors.push(unlowered(&key.func));
            return Step::Stop;
        };
        let f = &*body;
        let made = self.made_per_decl.entry(key.func.decl()).or_insert(0);
        *made += 1;
        if *made > LIMIT {
            // R08.2.10's edges stop at a trait's fn and see a walked field as no part of its
            // type; this limit is what finds growth through dispatch or a field walk.
            let at = key
                .func
                .decl()
                .or_else(|| f.maker.as_ref().and_then(FuncKey::decl));
            let name = f.name.clone();
            self.growth
                .push(cpl_ir::prog::Growth::Dispatch { name, at });
            return Step::Stop;
        }
        let made = self.v.bodies.instance(&key);
        self.take_made(&key, &made);
        match made.inst.clone() {
            Some(inst) => Step::Made(Box::new(self.number(inst))),
            None => Step::Stop,
        }
    }
    /// Instance `key` of body `f` as the key alone makes it, or nothing where it is refused.
    pub(crate) fn instance(&mut self, key: &InstKey, f: &Func<Ty>) -> Option<Instance> {
        // A fn used at a domain declared in its own body: inside that instance the type
        // argument and the local domain would be one type with two sizes. A run-time value
        // has to be keyed by its binding for this to run; until then it is refused.
        let named = crate::doms::key_tys(&key.targs, &key.sets);
        self.take_doms(&named);
        named.iter().for_each(|t| self.shape(t, key.checks));
        let owner = match &key.func {
            FuncKey::Lambda(_) => f.maker.as_ref().and_then(FuncKey::decl),
            k => k.decl(),
        };
        let mut doms = Vec::new();
        key.targs
            .iter()
            .for_each(|t| crate::doms::doms_of(t, &mut doms));
        let domains = &self.cache.taken.domains;
        let own = |d: &&cpl_ty::ty::DomId| {
            owner.is_some() && domains.get(*d).is_some_and(|x| x.owner == owner)
        };
        if let Some(d) = doms.iter().find(own) {
            self.errors.push(
                Unbuilt::DomainTypeArg {
                    func: f.name.clone(),
                    domain: Some(domains[d].name.clone()),
                }
                .into(),
            );
            return None;
        }
        let env = Env {
            checks: self.v.checks,
            targs: &key.targs,
            sets: &key.sets,
            own: None,
        };
        let d = self.v.decls;
        let reads = self.const_reads(&key.func, f);
        reads.iter().for_each(|c| _ = self.const_ty(*c));
        self.making.start(key.func.clone(), f.sites.clone());
        self.making.consts = reads.into_iter().collect();
        let mut func = match item_value(d, key) {
            true => value_only(f),
            false => self.body_of(f, &env),
        };
        if selfless(d, key) {
            func.body.clear();
        }
        let callees = self.making.take_callees();
        let consts = std::mem::take(&mut self.making.consts);
        Some(Instance {
            func,
            callees,
            consts,
            top: self.top.globals.len(),
        })
    }
    /// Instance `i` in the program's numbers: each const it reads gets its global, then each
    /// instance it names its number, in the order it named them.
    fn number(&mut self, i: Instance) -> Func<CTy> {
        let Instance {
            mut func,
            callees,
            consts,
            top,
        } = i;
        let globals: Vec<usize> = consts.iter().map(|c| self.konst(*c)).collect();
        // What reading the consts' types named is numbered with the instance's own.
        let named = self.making.take_callees().into_iter();
        let insts: Vec<usize> = (callees.into_iter().chain(named))
            .map(|k| self.intern(k))
            .collect();
        renumber(&mut func, &insts, &globals, top);
        func
    }
    /// The program: the instances with the consts' initializers at the top of `main`, the
    /// tables link built, its origins numbered and, where nothing was refused, its values
    /// threaded and its sizes checked finite; and what link reached, placed.
    pub(crate) fn finish(
        mut self,
        mut insts: Vec<Func<CTy>>,
        main: usize,
        events: bool,
    ) -> (Program, Vec<FuncKey>) {
        let (reads, index) = (&self.cache.const_reads, &self.table.index);
        (self.globals).init_consts(reads, index, &mut insts, main, self.v.checks);
        let globals = self.globals.types.clone();
        let mut global_rows: Vec<GlobalRow> =
            self.top.globals.iter().map(|g| g.row.clone()).collect();
        global_rows.append(&mut self.globals.rows);
        let reached = std::mem::take(&mut self.cache.taken.reached);
        let mut p = Program {
            insts,
            index: self.table.index,
            shown: self.table.shown,
            main,
            globals,
            consts: self.globals.by_const.clone(),
            global_rows,
            domains: std::mem::take(&mut self.cache.taken.domains),
            structs: self.cache.shapes.structs,
            sums: self.cache.shapes.sums,
            shares: BTreeMap::new(),
            origins: Vec::new(),
            hidden: Vec::new(),
            errors: self.errors,
            growth: self.growth,
        };
        let clean = |p: &Program| p.errors.is_empty() && p.growth.is_empty();
        if clean(&p) {
            let mine = events.then(|| crate::events::program_fns(self.v.decls, &p.insts));
            let shown = mine.map(|mine| crate::events::shown_by(&p, &mine));
            if events {
                values::thread_values(&mut p, shown);
            } else {
                values::by_key(
                    &mut p,
                    &self.table.keys,
                    &self.globals.by_const,
                    self.v.bodies,
                );
            }
        }
        if clean(&p) {
            finite::check_finite(&mut p);
        }
        crate::number_origins(&mut p);
        (p, reached)
    }
    /// Contract 8: for the type of each value an event can show, a parameter or result of a fn
    /// of the user's file or a top-level binding, the instance of the one `trace` role fn whose
    /// parameter takes it (decls rejects two that may take one type). A type no such fn takes
    /// gets none, and its events show no value. Nor does a type that holds a fn, such as a map view:
    /// showing it could run the program's code, and a trace never changes a run (Rtrace.9).
    pub(crate) fn trace_instances(&mut self, insts: &[Func<CTy>]) {
        let fillers = self.v.trace.to_vec();
        if fillers.is_empty() {
            return;
        }
        let mut tys = Vec::new();
        let program = crate::events::program_fns(self.v.decls, insts);
        for i in insts {
            let mine =
                matches!(&i.key, FuncKey::Decl(g) | FuncKey::Ctx(g, _) if program.contains(g));
            if mine && i.region.is_none() {
                let params = i.params[i.n_captures..].iter().map(|(l, _)| &i.locals[*l]);
                let named = (0..i.locals.len()).filter(|&l| crate::events::named(i, l));
                let named = named.map(|l| &i.locals[l]);
                tys.extend((params.chain([&i.ret]).chain(named)).map(|t| t.unlent().clone()));
            }
        }
        let top = |g: usize| (self.top.globals.get(g)).is_some_and(|x| x.row.top && !x.row.temp);
        let tops = (self.globals.types.iter().enumerate()).filter(|(g, _)| top(*g));
        tys.extend(tops.map(|(_, t)| t.clone()));
        cpl_ir::order::sort_in(&mut tys, self.v.decls);
        tys.dedup();
        tys.retain(|t| !self.cache.shapes.holds_fn(t, &mut BTreeSet::new()));
        for t in tys {
            let mut taking: Vec<(FnId, Vec<CTy>)> = Vec::new();
            for &f in &fillers {
                let d = self.v.decls;
                let mut binds = vec![None; d.n_generics(f)];
                let Some(param) = d.first_param(f) else {
                    continue;
                };
                if !fit_cty(param, &t, &mut binds) {
                    continue;
                }
                let Some(targs) = binds.into_iter().collect::<Option<Vec<CTy>>>() else {
                    continue;
                };
                let env = Env {
                    checks: self.v.checks,
                    targs: &targs,
                    sets: &[],
                    own: None,
                };
                let holds = (d.bounds(f).iter())
                    .all(|(i, tr, args)| self.has_bound(&Ty::Param(*i), *tr, args, &env));
                if holds {
                    taking.push((f, targs));
                }
            }
            let Some((first, targs)) = taking.into_iter().next() else {
                continue;
            };
            let key = InstKey {
                checks: self.v.checks,
                func: FuncKey::Decl(first),
                targs,
                sets: vec![],
            };
            self.intern(key.clone());
            self.table.shown.insert(t, key);
        }
        for k in self.making.take_callees() {
            self.intern(k);
        }
    }
    pub(crate) fn intern(&mut self, k: InstKey) -> usize {
        let i = match self.table.index.get(&k) {
            Some(i) => *i,
            None => {
                self.log_instance(&k);
                self.table.keys.push(k.clone());
                self.table.index.insert(k, self.table.keys.len() - 1);
                self.table.keys.len() - 1
            }
        };
        i
    }
}

/// `func`, made in its own numbers, in a program's: its `i`th callee is instance `insts[i]` and
/// the global after its `top` top-level ones it reads `c`th is `globals[c]`.
pub fn renumber(func: &mut Func<CTy>, insts: &[usize], globals: &[usize], top: usize) {
    cpl_ir::ir::visit_targets(&mut func.body, &mut |t| {
        if let Target::Inst(i) = t {
            *i = insts[*i];
        }
    });
    // A const read through a field is numbered at its root: `one.v` reads `one`.
    cpl_ir::ir::visit_places(&mut func.body, &mut |p| {
        if let Place::Global(g) = p.root_mut() {
            if let Some(c) = g.checked_sub(top) {
                *g = globals.get(c).copied().unwrap_or(usize::MAX);
            }
        }
    });
}
