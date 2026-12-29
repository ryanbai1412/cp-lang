//! The linker over the whole program: its phases, in order `new`, `seed`, `closed`,
//! `make_all` and `finish`, each instance made by `make_one` and numbered by `intern`.
use crate::{
    closed_fn, doms_of, finite, fit_cty, item_value, selfless, unlowered, value_only, values, via,
    Caches, Copies, Env, Globals, Inputs, Instances, Linker, Making, Roots, LIMIT,
};
use cpl_base::unbuilt::Unbuilt;
use cpl_ir::ir::{Func, FuncKey, GlobalRow};
use cpl_ir::order::Ordered;
use cpl_ir::prog::{CSet, CTy, InstKey, Program};
use cpl_ty::ty::{FnId, SetTy, Ty};
use std::collections::{BTreeMap, BTreeSet};

/// What making one instance ends in: the instance, or a stop that ends all making.
enum Step {
    Made(Box<Func<CTy>>),
    Stop,
}

impl<'a> Linker<'a> {
    pub(crate) fn new(v: Inputs<'a>) -> Self {
        let top = v.bodies.body(&FuncKey::Main).unwrap_or_default();
        Linker {
            v,
            cache: Caches::default(),
            table: Instances::default(),
            copies: Copies::default(),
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
        let none = Env {
            targs: &[],
            sets: &[],
            own: None,
            deps: &[],
            targ_deps: &[],
        };
        self.globals.types = (roots.globals.iter())
            .map(|g| self.ty(&top.globals[g.0].ty, &none).unlent().clone())
            .collect();
        self.intern(InstKey {
            func: FuncKey::Main,
            targs: vec![],
            sets: vec![],
        })
    }
    /// Every closed fn of the program is an instance too, called or not, so ownership checks
    /// each one once; a backend emits only what main reaches. A root's body is the program's
    /// lowering or the one link asks for.
    pub(crate) fn closed(&mut self, roots: &Roots) {
        let d = self.v.decls;
        let mut closed: Vec<FuncKey> = (roots.fns.iter())
            .filter(|k| self.body(k).is_some_and(|g| g.line != 0))
            .filter(|k| matches!(k, FuncKey::Decl(f) if closed_fn(d, *f)))
            .cloned()
            .collect();
        closed.sort_by(|a, b| a.cmp_in(b, d));
        // Uncalled, a fn's sets are what its own body puts there, which may hold closures that
        // name those sets: grown from empty until they hold all of it.
        for func in closed {
            let FuncKey::Decl(f) = func else { continue };
            let own = Env {
                targs: &[],
                sets: &[],
                own: Some(f),
                deps: &[],
                targ_deps: &[],
            };
            let sets: Vec<CSet> = (0..d.n_sets(f) + d.n_ret_sets(f))
                .map(|i| self.set_of(&SetTy::Param(i), &own))
                .collect();
            for k in sets.iter().flatten() {
                self.intern(k.clone());
            }
            self.intern(InstKey {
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
                match self.make_one(insts.len()) {
                    Step::Made(f) => insts.push(*f),
                    Step::Stop => return insts,
                }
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
        let d = self.v.decls;
        let key = self.table.keys[n].clone();
        let Some(body) = self.body(&key.func) else {
            self.errors.push(unlowered(&key.func));
            return Step::Stop;
        };
        let f = &*body;
        let made = self.made_per_decl.entry(key.func.decl()).or_insert(0);
        *made += 1;
        if *made > LIMIT {
            // R08.2.10's edges stop at a trait's fn; until they follow it to the impl, this
            // limit is what finds growth through dispatch.
            let at = key
                .func
                .decl()
                .or_else(|| f.maker.as_ref().and_then(FuncKey::decl));
            let name = f.name.clone();
            self.growth
                .push(cpl_ir::prog::Growth::Dispatch { name, at });
            return Step::Stop;
        }
        // A fn used at a domain declared in its own body: inside that instance the type
        // argument and the local domain would be one type with two sizes. A run-time value
        // has to be keyed by its binding for this to run; until then it is refused.
        let owner = match &key.func {
            FuncKey::Lambda(_) => f.maker.as_ref().and_then(FuncKey::decl),
            k => k.decl(),
        };
        let mut doms = Vec::new();
        key.targs.iter().for_each(|t| doms_of(t, &mut doms));
        let domains = &self.cache.taken.domains;
        if let Some(d) = (doms.iter()).find(|d| owner.is_some() && domains[*d].owner == owner) {
            self.errors.push(
                Unbuilt::DomainTypeArg {
                    func: f.name.clone(),
                    domain: Some(domains[d].name.clone()),
                }
                .into(),
            );
            return Step::Stop;
        }
        let env = Env {
            targs: &key.targs,
            sets: &key.sets,
            own: None,
            deps: &[],
            targ_deps: &[],
        };
        self.reach_consts(&key.func, f);
        (self.making).start(key.func.clone(), n, f.sites.clone());
        let mut inst = match item_value(d, &key) {
            true => value_only(f),
            false => self.instance(f, &env),
        };
        if selfless(d, &key) {
            inst.body.clear();
        }
        Step::Made(Box::new(inst))
    }
    /// The program: the instances with the consts' initializers at the top of `main`, the
    /// tables link built, its origins numbered and, where nothing was refused, its values
    /// threaded and its sizes checked finite; and what link reached, placed.
    pub(crate) fn finish(
        mut self,
        mut insts: Vec<Func<CTy>>,
        main: usize,
        events: bool,
    ) -> (Program, Vec<crate::Reach>) {
        (self.globals).init_consts(&self.cache.const_reads, &self.table.index, &mut insts, main);
        let globals = self.globals.types.clone();
        let mut global_rows: Vec<GlobalRow> =
            self.top.globals.iter().map(|g| g.row.clone()).collect();
        global_rows.append(&mut self.globals.rows);
        let reached = via::placed(
            std::mem::take(&mut self.cache.taken.reached),
            &self.table.keys,
            &self.table.calls,
            &self.table.asks,
        );
        let mut p = Program {
            insts,
            index: self.table.index,
            shown: self.table.shown,
            main,
            globals,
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
        crate::number_origins(&mut p);
        let clean = |p: &Program| p.errors.is_empty() && p.growth.is_empty();
        if clean(&p) {
            let mine = events.then(|| crate::events::program_fns(self.v.decls, &p.insts));
            let shown = mine.map(|mine| crate::events::shown_by(&p, &mine));
            values::thread_values(&mut p, shown);
        }
        if clean(&p) {
            finite::check_finite(&mut p);
        }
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
                tys.extend(params.chain([&i.ret]).map(|t| t.unlent().clone()));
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
                    targs: &targs,
                    sets: &[],
                    own: None,
                    deps: &[],
                    targ_deps: &[],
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
                func: FuncKey::Decl(first),
                targs,
                sets: vec![],
            };
            self.intern(key.clone());
            self.table.shown.insert(t, key);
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
        self.table
            .calls
            .push((self.making.cur, i, self.making.site.clone()));
        i
    }
}
