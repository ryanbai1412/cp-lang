//! The per-instance check (R08.2.13): a fn whose body walks or builds a type parameter's
//! fields is checked again at each list of concrete type arguments a concrete call reaches it
//! with, through any generic callers between. Each such check is a copy of the fn, numbered
//! with the context copies; link reads which copy an instance is and checks nothing itself.

use super::*;
use cpl_next_ir::ids::SourceId;

/// A call in a checked body: the fn or the trait's member it names, at its type arguments.
#[derive(Clone)]
pub(super) enum Edge {
    Fn(FnId, Vec<Ty>),
    Trait(TraitRef, String, Ty, Vec<Ty>),
}

fn edges(body: &TExpr, item: &ItemId, out: &mut Vec<(Edge, SourceId)>) {
    body.each(&mut |e| {
        if let TK::Block(stmts, _) = &e.kind {
            stmts.iter().for_each(|s| region_edge(s, item, out));
        }
        let edge = match &e.kind {
            TK::Call { f, .. } | TK::FnItem(f) => Edge::Fn(f.decl, f.targs.clone()),
            TK::CallTrait {
                tr,
                method,
                self_ty,
                targs,
                ..
            } => Edge::Trait(
                tr.clone(),
                method.clone(),
                (**self_ty).clone(),
                targs.to_vec(),
            ),
            _ => return,
        };
        out.push((edge, item.at(e.span)));
    });
}

/// A `for` over a generator call is a region, not a call expression: its callee is a call too.
fn region_edge(s: &TStmt, item: &ItemId, out: &mut Vec<(Edge, SourceId)>) {
    let TStmt::Region {
        callee: Callee::Fn(f),
        recv,
        args,
        body,
        ..
    } = s
    else {
        return;
    };
    let at = (recv.iter().map(|r| &**r).chain(args))
        .map(|(TArg::Value(e) | TArg::Mut(e))| e.span)
        .next()
        .unwrap_or(body.span);
    out.push((Edge::Fn(f.decl, f.targs.clone()), item.at(at)));
}

/// Whether `t` still names a type parameter, or with `var` an unsolved type.
fn open_in(t: &Ty, var: bool) -> bool {
    let open = |t: &Ty| open_in(t, var);
    match t {
        Ty::Param(_) | Ty::Error => true,
        Ty::Var(_) => var,
        Ty::Raw(e) | Ty::Ref(e) | Ty::Lent(e) | Ty::Mut(e) | Ty::RangeTo(e, ..) => open(e),
        Ty::Struct(_, ts, _) => ts.iter().any(open),
        Ty::Fn(ps, r, _) => ps.iter().any(open) || open(r),
        _ => false,
    }
}
fn open(t: &Ty) -> bool {
    open_in(t, true)
}
/// Whether `t` names a type parameter: an argument the instance itself decides (`chain`'s
/// `T`, fixed by what its walk yields) is still unsolved at the call, and the call is concrete.
fn generic(t: &Ty) -> bool {
    open_in(t, false)
}

/// Whether a recursion through walks grew its type arguments: one of them holds, inside it, what
/// it was, built from other types, where the fn was reached before: each round walks a larger
/// type (R08.2.13). A type built from none, like `()` closing a pack, grows nothing.
fn grew(t: &[Ty], t0: &[Ty]) -> bool {
    fn holds(t: &Ty, u: &Ty) -> bool {
        t == u
            || match t {
                Ty::Raw(e) | Ty::Ref(e) | Ty::Lent(e) | Ty::Mut(e) | Ty::RangeTo(e, ..) => {
                    holds(e, u)
                }
                Ty::Struct(_, ts, _) => ts.iter().any(|e| holds(e, u)),
                Ty::Fn(ps, r, _) => ps.iter().any(|e| holds(e, u)) || holds(r, u),
                _ => false,
            }
    }
    let compound = |u: &Ty| match u {
        Ty::Struct(_, ts, _) => !ts.is_empty(),
        Ty::Raw(_) | Ty::Ref(_) | Ty::Lent(_) | Ty::Mut(_) | Ty::RangeTo(..) | Ty::Fn(..) => true,
        _ => false,
    };
    // Each argument holds its earlier one, and one is larger: a pack's walk that drops its
    // head while another argument holds a field is no growth.
    let pairs = || t.iter().zip(t0);
    pairs().all(|(t, u)| holds(t, u)) && pairs().any(|(t, u)| t != u && compound(u))
}

/// A walk of the calls a concrete call reaches, through generic callers, to the instances of
/// walks of type parameters' fields they need.
struct Walk {
    /// The concrete call the walk is from.
    root: Option<SourceId>,
    /// The fns being walked and their type arguments, outermost first.
    stack: Vec<(FnId, Vec<Ty>)>,
    /// The fns that reach a walk of a type parameter's fields.
    reaching: HashSet<FnId>,
    seen: HashSet<(FnId, Option<SourceId>, Vec<Ty>)>,
    /// Whether an instance was checked.
    made: bool,
}

impl Cx<'_> {
    /// Checks each instance not yet checked that a concrete call reaches of a fn walking a type
    /// parameter's fields; whether there was one.
    pub(super) fn instances(
        &mut self,
        main: &[TStmt],
        ctx_fns: &mut Vec<(u32, FnId, TypedFn)>,
    ) -> bool {
        if self.per_instance.is_empty() {
            return false;
        }
        let reaching = self.reaching(ctx_fns);
        let mut roots = self.top_calls(main);
        let mut ids: Vec<FnId> = self.fns.keys().copied().collect();
        ids.sort_by_key(|id| (self.items.f(*id).made, self.items.fn_place(*id)));
        for id in ids {
            edges(&self.fns[&id].body, &self.items.f(id).item, &mut roots);
        }
        // An instance copy's calls are reached from the call that made it, not as roots.
        let insts: HashSet<u32> = self.ids.insts.values().copied().collect();
        for (_, id, tf) in ctx_fns.iter().filter(|c| !insts.contains(&c.0)) {
            edges(&tf.body, &self.items.f(*id).item, &mut roots);
        }
        let mut w = Walk {
            root: None,
            stack: Vec::new(),
            reaching,
            seen: HashSet::new(),
            made: false,
        };
        for (e, at) in roots {
            if let Some((g, im, t)) = self.instance_of(&e, &[]) {
                if !t.iter().any(generic) {
                    w.root = Some(at);
                    self.explore(g, im, t, &mut w, ctx_fns);
                }
            }
        }
        w.made
    }
    /// The fns that reach a fn walking a type parameter's fields through calls, a trait's
    /// member reaching each impl's.
    fn reaching(&self, ctx_fns: &[(u32, FnId, TypedFn)]) -> HashSet<FnId> {
        let mut calls: Vec<(FnId, Vec<FnId>)> = Vec::new();
        let bodies = (self.fns.iter().map(|(id, tf)| (*id, tf)))
            .chain(ctx_fns.iter().map(|(_, id, tf)| (*id, tf)));
        for (id, tf) in bodies {
            let mut es = Vec::new();
            edges(&tf.body, &self.items.f(id).item, &mut es);
            let mut to = Vec::new();
            for (e, _) in es {
                match e {
                    Edge::Fn(g, _) => to.push(g),
                    Edge::Trait(tr, m, ..) => {
                        to.extend(self.method_in(&self.items.t(tr.tr).methods, &m));
                        for im in live_impls(self.items, tr.tr) {
                            to.extend(self.method_in(&im.methods, &m));
                        }
                    }
                }
            }
            calls.push((id, to));
        }
        let mut reach = self.per_instance.clone();
        loop {
            let before = reach.len();
            for (id, to) in &calls {
                if to.iter().any(|g| reach.contains(g)) {
                    reach.insert(*id);
                }
            }
            if reach.len() == before {
                return reach;
            }
        }
    }
    /// The fn `e` calls, the impl it is checked for when that impl does not write it, and its
    /// type arguments, inside an instance at `targs`; `None` for a trait's member on a type
    /// still open.
    fn instance_of(&self, e: &Edge, targs: &[Ty]) -> Option<(FnId, Option<SourceId>, Vec<Ty>)> {
        let s = Subst {
            tys: targs,
            sets: &[],
        };
        let sub = |ts: &[Ty]| -> Vec<Ty> { ts.iter().map(|t| s.ty(&self.zonk(t))).collect() };
        match e {
            Edge::Fn(g, t) => Some((*g, None, sub(t))),
            Edge::Trait(tr, m, st, t) => {
                let st = s.ty(&self.zonk(st));
                if open(&st) {
                    return None;
                }
                let tr = TraitRef {
                    tr: tr.tr,
                    args: sub(&tr.args),
                };
                let own = sub(t);
                if let Some(c) = self.impls().choose(&st, &tr) {
                    let im = self.impls().imp(c.imp);
                    if let Some(f) = self.method_in(&im.methods, m) {
                        let not_its = matches!(self.items.f(f).owner, Some(Owner::Trait(_)));
                        let at_impl = not_its.then(|| im.at.clone());
                        if decls::borrowed_default(self.items, im, f) {
                            return Some((f, at_impl, vec![st]));
                        }
                        return Some((f, at_impl, c.binds.into_iter().chain(own).collect()));
                    }
                }
                let f = self.method_in(&self.items.t(tr.tr).methods, m)?;
                Some((
                    f,
                    None,
                    std::iter::once(st).chain(tr.args).chain(own).collect(),
                ))
            }
        }
    }
    fn explore(
        &mut self,
        g: FnId,
        im: Option<SourceId>,
        t: Vec<Ty>,
        w: &mut Walk,
        ctx_fns: &mut Vec<(u32, FnId, TypedFn)>,
    ) {
        let Some(root) = w.root.clone() else { return };
        if !w.reaching.contains(&g) {
            return;
        }
        let earlier = (w.stack.iter().rev()).find(|(h, t0)| *h == g && grew(&t, t0));
        if let Some((_, t0)) = earlier {
            let t0 = t0.clone();
            self.grows(g, &t0, &t, &w.stack, root);
            return;
        }
        if !w.seen.insert((g, im.clone(), t.clone())) {
            return;
        }
        let item = self.items.f(g).item.clone();
        let mut es = Vec::new();
        if self.per_instance.contains(&g) {
            let k = match self
                .ids
                .insts
                .get(&(self.body_key(g, im.clone()), t.clone()))
            {
                Some(k) => *k,
                None => {
                    w.made = true;
                    let Some(k) = self.check_instance(g, im, &t, &root, Some(ctx_fns)) else {
                        return;
                    };
                    k
                }
            };
            if let Some((_, _, tf)) = ctx_fns.iter().find(|c| c.0 == k) {
                edges(&tf.body, &item, &mut es);
            }
        } else if let Some(tf) = self.fns.get(&g) {
            edges(&tf.body, &item, &mut es);
        }
        w.stack.push((g, t.clone()));
        for (e, _) in es {
            if let Some((h, him, ht)) = self.instance_of(&e, &t) {
                if !ht.iter().any(generic) {
                    self.explore(h, him, ht, w, ctx_fns);
                }
            }
        }
        w.stack.pop();
    }
    /// Checks `g` at `targs`, reached first by the call `at`: what is wrong inside one of its
    /// walks is said at that call, with the field it is wrong at.
    /// The calls of the top level's statements, each at its line.
    pub(super) fn top_calls(&self, stmts: &[TStmt]) -> Vec<(Edge, SourceId)> {
        let mut out = Vec::new();
        let mut item = None;
        for s in stmts {
            match s {
                TStmt::Item(i) => item = Some(i.clone()),
                s => {
                    let Some(item) = &item else { continue };
                    region_edge(s, item, &mut out);
                    s.each(&mut |e| edges(e, item, &mut out));
                }
            }
        }
        out
    }
    /// The calls of the body at hand.
    pub(super) fn body_calls(&self, body: &TExpr) -> Vec<(Edge, SourceId)> {
        let mut out = Vec::new();
        edges(body, &self.b.item, &mut out);
        out
    }
    /// Whether `t`, read through what is solved so far, names a type parameter, or with `var`
    /// a variable still unsolved.
    /// `t` with each variable still open a fresh one of the body at hand.
    pub(super) fn fresh_open(&mut self, t: &Ty) -> Ty {
        match t {
            Ty::Var(v) => match self.tys[*v].clone() {
                Some(n) => self.fresh_open(&n),
                None => self.new_ty(),
            },
            Ty::Raw(e) => Ty::Raw(Box::new(self.fresh_open(e))),
            Ty::Ref(e) => Ty::Ref(Box::new(self.fresh_open(e))),
            Ty::Lent(e) => Ty::Lent(Box::new(self.fresh_open(e))),
            Ty::Mut(e) => Ty::Mut(Box::new(self.fresh_open(e))),
            Ty::Struct(s, ts, ss) => {
                let ts = ts.iter().map(|t| self.fresh_open(t)).collect();
                Ty::Struct(*s, ts, ss.clone())
            }
            Ty::Fn(ps, r, x) => {
                let ps = ps.iter().map(|t| self.fresh_open(t)).collect();
                Ty::Fn(ps, Box::new(self.fresh_open(r)), x.clone())
            }
            t => t.clone(),
        }
    }
    fn open_now(&self, t: &Ty, var: bool) -> bool {
        match self.shallow(t) {
            Ty::Var(_) => var,
            Ty::Param(_) | Ty::Error => true,
            Ty::Raw(e) | Ty::Ref(e) | Ty::Lent(e) | Ty::Mut(e) | Ty::RangeTo(e, ..) => {
                self.open_now(&e, var)
            }
            Ty::Struct(_, ts, _) => ts.iter().any(|t| self.open_now(t, var)),
            Ty::Fn(ps, r, _) => ps.iter().any(|t| self.open_now(t, var)) || self.open_now(&r, var),
            _ => false,
        }
    }
    /// The instances the body at hand needs before it closes: a call to a fn walking a type
    /// parameter's fields at type arguments that walk decides (`chain`'s `T`, what it yields)
    /// has its instance checked now, so what the instance fixes reaches this body's types.
    pub(super) fn demand_open(&mut self, calls: Vec<(Edge, SourceId)>) {
        for (e, at) in calls {
            let Edge::Fn(g, t) = e else { continue };
            // What the call passes in must be settled first: an instance checked over a literal's
            // open type would pick that type's impls by itself.
            let given = call::given(self.items, g);
            let settled = (0..t.len()).all(|i| !self.open_now(&t[i], given.contains(&i)));
            if !settled || !t.iter().any(|t| self.open_now(t, true)) {
                continue;
            }
            let f = self.items.f(g);
            let checkable =
                !matches!(f.body, cpl_next_decls::decls::Body::None) && f.intrinsic.is_none();
            let done = self.fns.contains_key(&g) || self.done.contains(&g);
            if checkable && !done && !self.ret_busy.contains(&g) {
                self.check_now(g);
            }
            let key: Vec<Ty> = t.iter().map(|t| self.concrete(t)).collect();
            let body = self.body_key(g, None);
            if self.per_instance.contains(&g) && !self.ids.insts.contains_key(&(body, key)) {
                self.check_instance(g, None, &t, &at, None);
            }
        }
    }
    /// Checks `g`'s instance at `targs`, for the impl written at `im` when it does not write `g`, reached
    /// from the call `at`; its copy, or `None` for one reaching itself at a type that grows.
    fn check_instance(
        &mut self,
        g: FnId,
        im: Option<SourceId>,
        targs: &[Ty],
        at: &SourceId,
        into: Option<&mut Vec<(u32, FnId, TypedFn)>>,
    ) -> Option<u32> {
        let given = targs;
        let targs: Vec<Ty> = given.iter().map(|t| self.concrete(t)).collect();
        let targs = &targs[..];
        let earlier = (self.inst_stack.iter().rev()).find(|(h, t0)| *h == g && grew(targs, t0));
        if let Some((_, t0)) = earlier {
            let (t0, stack) = (t0.clone(), self.inst_stack.clone());
            self.grows(g, &t0, targs, &stack, at.clone());
            return None;
        }
        let body = self.body_key(g, im);
        let k = self.ids.next_copy();
        self.ids.insts.insert((body.clone(), targs.to_vec()), k);
        let (n, reported) = (self.errors.len(), self.reported.clone());
        let outer = std::mem::take(&mut self.walk_errs);
        self.inst_stack.push((g, targs.to_vec()));
        let tf = self.nested(g, k, Some(targs.to_vec()));
        self.inst_stack.pop();
        let fixed = std::mem::take(&mut self.inst_done);
        for (t, f) in given.iter().zip(&fixed) {
            self.unify(t, f);
        }
        self.ids.insts.remove(&(body.clone(), targs.to_vec()));
        // What the copy says that the generic check of the body said already is said once.
        let copy = self.errors.split_off(n);
        let fresh: Vec<Msg> = copy
            .into_iter()
            .filter(|m| !self.errors.contains(m))
            .collect();
        self.reported = reported;
        let mut said = std::mem::replace(&mut self.walk_errs, outer);
        said.extend(fresh);
        // Another call reached the same instance first: this check of it is that one's.
        if let Some(&old) = self.ids.insts.get(&(body.clone(), fixed.clone())) {
            return Some(old);
        }
        self.ids.insts.insert((body, fixed.clone()), k);
        match into {
            Some(v) => v.push((k, g, tf)),
            None => self.inst_fns.push((k, g, tf)),
        }
        let name = self.items.f(g).name.clone();
        let shown: Vec<String> = fixed.iter().map(|t| self.show(t)).collect();
        let label = format!("this call checks `{name}` at `{}`", shown.join(", "));
        for mut m in said {
            m.labels.insert(0, (at.clone(), label.clone()));
            m.at = Some(at.clone());
            if !self.errors.contains(&m) {
                self.errors.push(m);
            }
        }
        Some(k)
    }
    /// A walk reached again at larger type arguments than it is being checked at: its
    /// instances would never end (R08.2.13).
    fn grows(&mut self, g: FnId, t0: &[Ty], t: &[Ty], stack: &[(FnId, Vec<Ty>)], at: SourceId) {
        let show = |cx: &Self, ts: &[Ty]| -> String {
            ts.iter().map(|t| cx.show(t)).collect::<Vec<_>>().join(", ")
        };
        let from = stack.iter().rposition(|(h, _)| *h == g).unwrap_or(0);
        let mut names: Vec<String> = (stack[from..].iter())
            .map(|(h, _)| self.items.f(*h).name.clone())
            .collect();
        names.dedup();
        let text = format!(
            "`{}` reaches itself at `{}` while checked at `{}`: a walk of a type parameter's fields is checked at each type it is called at, and these grow without end",
            names.join("` → `"),
            show(self, t),
            show(self, t0),
        );
        let code = cpl_diag::codes::GROWING_INSTANTIATION;
        let mut msg = Msg::at(at, Msg::verdict(code, text));
        msg.help = Some(
            "walk a field's own fields in its type's impl, so each type is walked by its own"
                .to_string(),
        );
        if !self.growth.contains(&msg) {
            self.growth.push(msg);
        }
    }
}

/// What check says of one instance link reaches of a fn walking a type parameter's fields
/// (R08.2.13).
pub struct InstanceAnswer {
    /// The copy it is checked as; `None` where it reaches itself at a type that grows (E0319).
    pub copy: Option<u32>,
    /// Its body at the instance's types, when this answer made the copy: `None` with a copy is
    /// one another call made first.
    pub typed: Option<TypedFn>,
    pub msgs: Vec<Msg>,
    /// The lambdas its body makes, for the program's `Typed` it is lowered with.
    pub lambdas: Vec<(LambdaId, LambdaInfo)>,
}

/// The instances link asks for once the program is checked, each checked once: an instance
/// asked again is its first answer.
pub struct Instances<'a> {
    v: Views<'a>,
    bodies: &'a dyn views::Bodies,
    values: &'a dyn Consts,
    judge: Option<cpl_next_ir::build::Judge>,
    checks: Checks,
    seed: Seed,
    answers: HashMap<(BodyKey, Vec<Ty>), InstanceAnswer>,
    /// The instance whose body asked for each: the chain a growth is said along.
    by: HashMap<(BodyKey, Vec<Ty>), (BodyKey, Vec<Ty>)>,
}

/// What the program's check found that a body checked after it reads: its globals, domains,
/// ranges, results and ids, written out. Its open variables and half-checked state are not
/// kept: each instance is checked by a check of its own over these (R08.2.13).
#[derive(Default)]
struct Seed {
    globals: Vec<Local>,
    /// The globals a name in the program's own scope finds.
    named: Vec<LocalId>,
    top_slots: Vec<LocalId>,
    consts: HashMap<decls::ConstId, LocalId>,
    domains: Domains,
    dom_rows: Vec<ImplDecl>,
    ranges: Vec<RangeInfo>,
    top_ranges: HashMap<SourceId, RangeInfo>,
    found_ret: HashMap<FnId, Ty>,
    done: HashSet<FnId>,
    param_adds: HashMap<(FnId, usize), Vec<Member>>,
    per_instance: HashSet<FnId>,
    lambdas: HashMap<LambdaId, LambdaInfo>,
    ids: Ids,
    errors: Vec<Msg>,
    reported: HashSet<(u8, u32)>,
    unmet_said: HashSet<(SourceId, Ty, TraitId)>,
}

macro_rules! seed_fields {
    ($($f:ident),*) => {
        impl Seed {
            /// What `cx` found, written out; `cx` keeps its open variables only.
            fn take(cx: &mut Cx) -> Seed {
                let mut s = Seed { $($f: std::mem::take(&mut cx.$f),)* ..Default::default() };
                for g in &mut s.globals {
                    g.ty = cx.zonk(&g.ty);
                }
                for t in s.found_ret.values_mut() {
                    *t = cx.zonk(t);
                }
                s.done.extend(cx.fns.keys().copied());
                s.named = std::mem::take(&mut cx.global_names).into_values().collect();
                s
            }
            fn put(self, cx: &mut Cx) {
                $(cx.$f = self.$f;)*
                let names = self.named.iter().map(|&g| (cx.globals[g].name.clone(), g));
                cx.global_names = names.collect();
            }
        }
    };
}
seed_fields!(
    globals,
    top_slots,
    consts,
    domains,
    dom_rows,
    ranges,
    top_ranges,
    found_ret,
    done,
    param_adds,
    per_instance,
    lambdas,
    ids,
    errors,
    reported,
    unmet_said
);

impl<'a> Instances<'a> {
    pub(super) fn new(mut cx: Cx<'a>) -> Self {
        Instances {
            v: cx.views(),
            bodies: cx.bodies,
            values: cx.values,
            judge: cx.judge.clone(),
            checks: cx.checks,
            seed: Seed::take(&mut cx),
            answers: HashMap::new(),
            by: HashMap::new(),
        }
    }
    /// The key of `f`'s own body, checked under no context.
    pub fn body_key(&self, f: FnId) -> BodyKey {
        super::body_key(self.v.items, f, None)
    }
    /// The instance of `key` at `targs`, asked by the call `at` in `demanded_by`'s body.
    pub fn answer(
        &mut self,
        key: &BodyKey,
        targs: &[Ty],
        demanded_by: Option<&(BodyKey, Vec<Ty>)>,
        at: SourceId,
    ) -> &InstanceAnswer {
        let k = (key.clone(), targs.to_vec());
        if !self.answers.contains_key(&k) {
            if let Some(d) = demanded_by {
                self.by.insert(k.clone(), d.clone());
            }
            let a = self.check(&k, at);
            self.answers.insert(k.clone(), a);
        }
        &self.answers[&k]
    }
    fn check(&mut self, k: &(BodyKey, Vec<Ty>), at: SourceId) -> InstanceAnswer {
        let items = self.v.items;
        let none = |copy| InstanceAnswer {
            copy,
            typed: None,
            msgs: Vec::new(),
            lambdas: Vec::new(),
        };
        let Some(g) = k.0.fn_id(items) else {
            return none(None);
        };
        // One the program's own check made is that copy.
        if let Some(&old) = self.seed.ids.insts.get(k) {
            return none(Some(old));
        }
        // Each asker was answered before what it asks, so the chain ends.
        let mut stack = Vec::new();
        let mut up = self.by.get(k);
        while let Some(d) = up {
            stack.extend(d.0.fn_id(items).map(|h| (h, d.1.clone())));
            up = self.by.get(d);
        }
        stack.reverse();
        let (v, judge) = (self.v.clone(), self.judge.clone());
        let mut cx = Cx::new(
            v,
            self.bodies,
            self.values,
            judge,
            self.checks,
            &Ids::default(),
        );
        std::mem::take(&mut self.seed).put(&mut cx);
        let (n, m) = (cx.errors.len(), cx.growth.len());
        cx.inst_stack = stack;
        let mut made = Vec::new();
        let had: HashSet<LambdaId> = cx.lambdas.keys().copied().collect();
        let copy = cx.check_instance(g, k.0.at_impl.clone(), &k.1, &at, Some(&mut made));
        cx.inst_stack.clear();
        let mut msgs = cx.errors.split_off(n);
        let growth = cx.growth.split_off(m);
        let code = cpl_diag::codes::GROWING_INSTANTIATION;
        // R08.2.10 said already that these calls grow.
        if !cx.errors.iter().any(|m| m.code == code) {
            msgs.extend(growth);
        }
        let typed = made.pop().map(|(_, _, tf)| tf);
        let lambdas = (cx.lambdas.iter())
            .filter(|(id, _)| !had.contains(id))
            .map(|(id, l)| (*id, l.clone()))
            .collect();
        self.seed = Seed::take(&mut cx);
        InstanceAnswer {
            copy,
            typed,
            msgs,
            lambdas,
        }
    }
}
