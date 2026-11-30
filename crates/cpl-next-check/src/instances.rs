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
}

fn edges(body: &TExpr, item: &ItemId, out: &mut Vec<(Edge, SourceId)>) {
    body.each(&mut |e| {
        if let TK::Block(stmts, _) = &e.kind {
            stmts.iter().for_each(|s| region_edge(s, item, out));
        }
        let edge = match &e.kind {
            TK::Call { f, .. } | TK::FnItem(f) => Edge::Fn(f.decl, f.targs.clone()),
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

impl Cx<'_> {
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
    /// `t`, settled in its caller's store, with each variable the caller left open a fresh one
    /// of the body at hand.
    pub(super) fn fresh_open(&mut self, t: &Ty) -> Ty {
        match t {
            Ty::Var(_) => self.new_ty(),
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
            let Edge::Fn(g, t) = e;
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
            if checkable && !self.fns.contains_key(&g) && !self.ret_busy.contains(&g) {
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
        into: Option<&mut Vec<(u64, FnId, TypedFn)>>,
    ) -> Option<u64> {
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
        let k = copy_of(&body, Some(targs));
        self.ids.insts.insert((body.clone(), targs.to_vec()), k);
        let n = self.errors.len();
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
    pub copy: Option<u64>,
    /// Its body at the instance's types, when this answer made the copy: `None` with a copy is
    /// one another call made first.
    pub typed: Option<TypedFn>,
    pub msgs: Vec<Msg>,
    /// The lambdas its body makes, for the program's `Typed` it is lowered with.
    pub lambdas: Vec<(LambdaId, LambdaInfo)>,
}

/// What check says of one fn's body, or one context copy of it, that link reaches and the
/// program's check did not: its body, what is wrong in it, and the lambdas it makes.
pub struct BodyAnswer {
    pub typed: TypedFn,
    pub msgs: Vec<Msg>,
    pub lambdas: Vec<(LambdaId, LambdaInfo)>,
}

/// The lambdas checked since `had`.
fn made_lambdas(cx: &Cx, had: &HashSet<LambdaId>) -> Vec<(LambdaId, LambdaInfo)> {
    (cx.lambdas.iter())
        .filter(|(id, _)| !had.contains(id))
        .map(|(id, l)| (*id, l.clone()))
        .collect()
}

/// The instances link asks for once the program is checked, each checked once: an instance
/// asked again is its first answer.
pub struct Instances<'a> {
    cx: Cx<'a>,
    answers: HashMap<(BodyKey, Vec<Ty>), InstanceAnswer>,
    /// The instance whose body asked for each: the chain a growth is said along.
    by: HashMap<(BodyKey, Vec<Ty>), (BodyKey, Vec<Ty>)>,
}

impl<'a> Instances<'a> {
    pub(super) fn new(cx: Cx<'a>) -> Self {
        Instances {
            cx,
            answers: HashMap::new(),
            by: HashMap::new(),
        }
    }
    /// The key of `f`'s own body, checked under no context.
    pub fn body_key(&self, f: FnId) -> BodyKey {
        self.cx.body_key(f, None)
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
        let cx = &mut self.cx;
        let Some(g) = k.0.fn_id(cx.items) else {
            let (copy, typed, msgs) = (None, None, Vec::new());
            let lambdas = Vec::new();
            return InstanceAnswer {
                copy,
                typed,
                msgs,
                lambdas,
            };
        };
        // One the program's own check made is that copy.
        if let Some(&old) = cx.ids.insts.get(k) {
            let (copy, typed, msgs) = (Some(old), None, Vec::new());
            let lambdas = Vec::new();
            return InstanceAnswer {
                copy,
                typed,
                msgs,
                lambdas,
            };
        }
        // Each asker was answered before what it asks, so the chain ends.
        let mut stack = Vec::new();
        let mut up = self.by.get(k);
        while let Some(d) = up {
            stack.extend(d.0.fn_id(cx.items).map(|h| (h, d.1.clone())));
            up = self.by.get(d);
        }
        stack.reverse();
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
        let lambdas = made_lambdas(cx, &had);
        InstanceAnswer {
            copy,
            typed,
            msgs,
            lambdas,
        }
    }
    /// Library const `c`'s global row and checked initializer, once a body's check read it.
    /// The global the program's top-level value `t` binds.
    pub fn top(&self, t: cpl_next_ir::ty::TopValueId) -> Option<usize> {
        let i = (self.cx.top_keys.iter()).position(|k| k.2 == t)?;
        Some(self.cx.top_slots[i])
    }
    pub fn konst(&self, c: cpl_next_ir::ids::ItemNo) -> Option<(Local, TypedFn)> {
        self.cx.consts.get(&c).cloned()
    }
    /// `g`'s own body, checked once when link first reaches it: `None` for one with no body
    /// to check or checked already.
    pub fn body(&mut self, g: FnId) -> Option<BodyAnswer> {
        let cx = &mut self.cx;
        let f = cx.items.f(g);
        let of_trait = matches!(f.owner, Some(Owner::Trait(_)));
        let lowered_intrinsic = f.intrinsic.is_some() && !of_trait;
        let undeclared = matches!(f.body, decls::Body::None) && !of_trait;
        if lowered_intrinsic || undeclared {
            return None;
        }
        // One an instance's check needed first (its result type) is checked already.
        if let Some(typed) = cx.fns.get(&g) {
            let (typed, msgs, lambdas) = (typed.clone(), Vec::new(), Vec::new());
            return Some(BodyAnswer {
                typed,
                msgs,
                lambdas,
            });
        }
        let n = cx.errors.len();
        let had: HashSet<LambdaId> = cx.lambdas.keys().copied().collect();
        let typed = cx.check_fn(g, Vec::new());
        cx.fns.insert(g, typed.clone());
        Some(self.answered(typed, n, &had))
    }
    /// `g`'s context copy `k`, made by a call checked since the program's check, checked once
    /// when link first reaches it.
    pub fn copy(&mut self, g: FnId, k: u64) -> Option<BodyAnswer> {
        let cx = &mut self.cx;
        let i = (cx.ctx_pending.iter()).position(|(id, c, ..)| *id == g && *c == k)?;
        let (id, k, frames, key) = cx.ctx_pending.remove(i);
        let n = cx.errors.len();
        let had: HashSet<LambdaId> = cx.lambdas.keys().copied().collect();
        cx.copy = k;
        let mut typed = cx.check_fn(id, frames);
        typed.ctx = key;
        cx.copy = 0;
        Some(self.answered(typed, n, &had))
    }
    fn answered(&mut self, typed: TypedFn, n: usize, had: &HashSet<LambdaId>) -> BodyAnswer {
        let cx = &mut self.cx;
        let msgs = cx.errors.split_off(n);
        let lambdas = made_lambdas(cx, had);
        BodyAnswer {
            typed,
            msgs,
            lambdas,
        }
    }
}
