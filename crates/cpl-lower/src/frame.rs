//! What lowering holds, by how long it lives: a fn's local table (`Frame`), swapped whole for
//! a lambda's or a case's; the settings where the code is (`Scope`), put back as a block ends;
//! the checker's facts of the body (`Body`); the lambdas being lifted (`Lift`); and what the
//! lowering gives (`Out`).
use super::*;
use std::collections::BTreeMap;

/// A lowering in progress: what it reads, fixed for the call, and the state it holds.
pub(super) struct Lw<'a> {
    pub(super) items: &'a dyn Signatures,
    /// Whether a fn has a checked body of its own.
    pub(super) checked: &'a dyn Fn(FnId) -> bool,
    /// The lambdas the code being lowered owns, as the checker typed them.
    pub(super) infos: &'a BTreeMap<LambdaId, LambdaInfo>,
    /// The globals' rows as the checker bound them.
    pub(super) rows: &'a [Local],
    /// The globals' types, a lent mark added where one is bound to a value that lends.
    pub(super) globals: &'a [Ty],
    pub(super) out: Out,
    pub(super) body: Body,
    pub(super) f: Frame,
    pub(super) scope: Scope,
    pub(super) lift: Lift,
    /// How many `Seq`s have started, so each gets its own id.
    pub(super) seqs: u32,
    /// The checks the code lowered so far asked about, kept or not (`Lowered::reaches`).
    pub(super) asked: Checks,
}

/// The local table of the fn, lambda or case being lowered, with its sites and result type.
pub(super) struct Frame {
    locals: Vec<Ty>,
    /// A binding around a lambda, or a lambda's parameter, mapped to the local standing for it.
    remap: BTreeMap<VarRef, usize>,
    /// The lambda's captures that hold an address: its body reads them where they point.
    by_addr: BTreeSet<usize>,
    /// The result type: a value returned as another type is held, then read as it.
    ret: Ty,
    sites: Vec<SourceId>,
    origins: Vec<u32>,
}

/// Where the code being lowered is: put back whole as the block it is in ends.
#[derive(Clone)]
pub(super) struct Scope {
    /// The fn copy, top level or case being lowered: the maker of each lambda written in it.
    pub(super) maker: FuncKey,
    /// The checks kept here relative to the build (`TStmt::Checks`, R09.4).
    pub(super) keeps: Keeps,
    /// Where the item being lowered starts: spans are relative to it.
    pub(super) off: ItemId,
    /// The bound tests around the code, each with the branch it is in.
    pub(super) guards: Vec<Guard>,
}

/// The checker's facts of the body being lowered, the same in every lambda it makes.
pub(super) struct Body {
    /// The fn's own bindings' types by the checker's numbers, as lowering refines them. A
    /// lambda's body binds these numbers too, even inside another lambda with a table of its own.
    pub(super) fn_locals: Vec<Ty>,
    /// The names of the fn's own bindings, empty at top level.
    pub(super) tnames: Vec<String>,
    /// Which of the fn's own bindings are temporaries (`Local::temp`).
    pub(super) ttemps: Vec<bool>,
    /// Which of the fn's own bindings are `var`s or hold heap values.
    pub(super) mut_locals: Vec<bool>,
    /// The `var`s among them: a closure writes these through its capture.
    pub(super) var_locals: Vec<bool>,
    pub(super) in_main: bool,
    /// The fn is one the compiler wrote, a derived impl's: like std's, a check it makes fails at
    /// the line that called it.
    pub(super) made: bool,
}

/// The lambdas being lifted.
#[derive(Default)]
pub(super) struct Lift {
    /// The lambdas being lowered, each with its own value as its body makes it: its captures.
    /// A nested fn's siblings are in its group and share its captures.
    pub(super) selves: Vec<(Vec<LambdaId>, Vec<Expr<Ty>>)>,
    /// What each nested fn of the blocks being lowered reads from around it, its group's together.
    pub(super) group_free: BTreeMap<LambdaId, BTreeSet<VarRef>>,
}

/// What lowering gives beside the body's own fn.
#[derive(Default)]
pub(super) struct Out {
    pub(super) lambda_locals: BTreeMap<VarRef, (LambdaId, usize)>,
    /// The `@intrinsic` fns used as values: each is made a fn whose body is its operation.
    pub(super) intrinsic_values: Vec<FnId>,
    pub(super) lambdas: Vec<Func<Ty>>,
    pub(super) errors: Vec<Msg>,
    /// The code of one test case, once main's `Cases` is lowered.
    pub(super) case: Option<Func<Ty>>,
}

/// Which names a fn's locals take.
pub(super) enum Named {
    /// A fn's or const's: its own bindings first, then those its remap stands for.
    Own,
    /// Main's or a lambda's: only the bindings its remap stands for.
    Around,
    /// A case's: none.
    Unnamed,
}

/// Everything of a lowered fn but its local table.
pub(super) struct Head {
    pub(super) key: FuncKey,
    pub(super) name: String,
    pub(super) params: Vec<(usize, Mode)>,
    pub(super) n_captures: usize,
    pub(super) body: Vec<Stmt<Ty>>,
    pub(super) ret: Ty,
    pub(super) region: Option<(Hands, Ty)>,
    pub(super) written: bool,
    pub(super) maker: Option<FuncKey>,
    pub(super) shown: String,
    pub(super) guards: Vec<Guard>,
    pub(super) owned_result: bool,
    pub(super) moving: bool,
    pub(super) fast: Option<Intr>,
    pub(super) named: Named,
}

impl Head {
    /// A head of no parameters, captures or result, made by nothing: the top level's or a
    /// case fn's.
    pub(super) fn unit(
        key: FuncKey,
        name: String,
        shown: String,
        body: Vec<Stmt<Ty>>,
        named: Named,
    ) -> Head {
        Head {
            key,
            name,
            params: Vec::new(),
            n_captures: 0,
            body,
            ret: Ty::Unit,
            region: None,
            written: false,
            maker: None,
            shown,
            guards: Vec::new(),
            owned_result: false,
            moving: false,
            fast: None,
            named,
        }
    }
}

impl Frame {
    pub(super) fn new(ret: Ty) -> Frame {
        let (sites, origins) = fresh_sites();
        Frame {
            locals: Vec::new(),
            remap: BTreeMap::new(),
            by_addr: BTreeSet::new(),
            ret,
            sites,
            origins,
        }
    }
    /// The frame of a body written in item `off`, its locals as the check left them.
    pub(super) fn of_body(locals: Vec<Ty>, ret: Ty, off: &ItemId) -> Frame {
        let mut f = Frame::new(ret);
        f.locals = locals;
        f.sites[0] = off.at(Span::default());
        f
    }
    pub(super) fn temp(&mut self, ty: Ty) -> usize {
        self.locals.push(ty);
        self.locals.len() - 1
    }
    pub(super) fn ty(&self, l: usize) -> &Ty {
        &self.locals[l]
    }
    pub(super) fn get(&self, l: usize) -> Option<&Ty> {
        self.locals.get(l)
    }
    /// A lifted generic's bindings have no concrete type in the enclosing
    /// frame. Keep slot indices stable for the remaining bindings.
    pub(super) fn retire(&mut self, v: VarRef) {
        if let Place::Local(slot) = self.var(v) {
            self.locals[slot] = Ty::Unit;
        }
    }
    pub(super) fn ret(&self) -> &Ty {
        &self.ret
    }
    pub(super) fn remapped(&self, v: &VarRef) -> Option<usize> {
        self.remap.get(v).copied()
    }
    /// The local standing for `v`, which the frame maps.
    pub(super) fn local_of(&self, v: &VarRef) -> usize {
        self.remap[v]
    }
    pub(super) fn map(&mut self, v: VarRef, l: usize) {
        self.remap.insert(v, l);
    }
    /// A new local standing for capture `v`, holding its address where `addr`.
    pub(super) fn capture(&mut self, v: VarRef, ty: Ty, addr: bool) -> usize {
        let l = self.temp(ty);
        if addr {
            self.by_addr.insert(l);
        }
        self.map(v, l);
        l
    }
    pub(super) fn holds_addr(&self, l: usize) -> bool {
        self.by_addr.contains(&l)
    }
    pub(super) fn var(&self, v: VarRef) -> Place<Ty> {
        if let Some(l) = self.remap.get(&v) {
            if self.by_addr.contains(l) {
                return Place::Deref(Box::new(Place::Local(*l)));
            }
            return Place::Local(*l);
        }
        match v {
            VarRef::Local(i) => Place::Local(i),
            VarRef::Global(i) => Place::Global(i),
            VarRef::Named(n) => Place::Named(n),
        }
    }
    /// A new site at `at`, which names the user's code where `user`.
    pub(super) fn site(&mut self, at: SourceId, named: bool) -> Site {
        self.origins.push(u32::from(named));
        self.sites.push(at);
        (self.sites.len() - 1) as Site
    }
    /// The fn this frame lowered, named from `body` and the globals' `rows`.
    pub(super) fn into_func(self, body: &Body, rows: &[Local], head: Head) -> Func<Ty> {
        let (own_names, own_temps, own_vars, remap): (&[String], &[bool], &[bool], bool) =
            match head.named {
                Named::Own => (&body.tnames, &body.ttemps, &body.var_locals, true),
                Named::Around => (&[], &[], &[], true),
                Named::Unnamed => (&[], &[], &[], false),
            };
        let names = self.names(body, rows, own_names, remap);
        let vars = self.vars(body, rows, own_vars, remap);
        let temps = if remap {
            temps(
                self.locals.len(),
                own_temps,
                Some(&self.remap),
                &body.ttemps,
                rows,
            )
        } else {
            temps(self.locals.len(), own_temps, None, &[], &[])
        };
        Func {
            cpp: None,
            key: head.key,
            name: head.name,
            params: head.params,
            n_captures: head.n_captures,
            names,
            temps,
            vars,
            locals: self.locals,
            body: head.body,
            ret: head.ret,
            region: head.region,
            written: head.written,
            sites: self.sites,
            origins: self.origins,
            views: Vec::new(),
            lent: Vec::new(),
            drops: Vec::new(),
            maker: head.maker,
            shown: head.shown,
            guards: head.guards,
            owned_result: head.owned_result,
            moving: head.moving,
            declared: Vec::new(),
            fast: head.fast,
        }
    }
    /// What a message calls each local: `own` names its first ones, and with `remap`, a local
    /// standing for a binding around it takes that binding's name.
    fn names(&self, body: &Body, rows: &[Local], own: &[String], remap: bool) -> Vec<String> {
        let mut ns: Vec<String> = (0..self.locals.len())
            .map(|l| own.get(l).cloned().unwrap_or_default())
            .collect();
        for (v, &l) in self.remap.iter().filter(|_| remap) {
            let name = match v {
                VarRef::Local(i) => body.tnames.get(*i),
                VarRef::Global(g) => rows.get(*g).map(|g| &g.name),
                VarRef::Named(_) => None,
            };
            if let (Some(n), Some(slot)) = (name, ns.get_mut(l)) {
                n.clone_into(slot);
            }
        }
        ns
    }
    /// Which locals are `var`s, as `names` finds their names.
    fn vars(&self, body: &Body, rows: &[Local], own: &[bool], remap: bool) -> Vec<bool> {
        let mut vs: Vec<bool> = (0..self.locals.len())
            .map(|l| own.get(l).copied().unwrap_or(false))
            .collect();
        for (v, &l) in self.remap.iter().filter(|_| remap) {
            let var = match v {
                VarRef::Local(i) => body.var_locals.get(*i).copied(),
                VarRef::Global(g) => rows.get(*g).map(|g| g.mutable),
                VarRef::Named(_) => None,
            };
            if let (Some(var), Some(slot)) = (var, vs.get_mut(l)) {
                *slot = var;
            }
        }
        vs
    }
}

/// Which of the `n` locals of a fn being lowered are temporaries, as `Frame::names` finds their
/// names: `own` gives the first ones, and through `remap` a local standing for a binding takes
/// that binding's `Local::temp` (`locals` the fn's, `globals` the program's). Every other local
/// lowering made is one.
fn temps(
    n: usize,
    own: &[bool],
    remap: Option<&BTreeMap<VarRef, usize>>,
    locals: &[bool],
    globals: &[Local],
) -> Vec<bool> {
    let mut ts: Vec<bool> = (0..n)
        .map(|l| own.get(l).copied().unwrap_or(true))
        .collect();
    for (v, &l) in remap.into_iter().flatten() {
        let temp = match v {
            VarRef::Local(i) => locals.get(*i).copied(),
            VarRef::Global(g) => globals.get(*g).map(|g| g.temp),
            VarRef::Named(_) => None,
        };
        if let (Some(temp), Some(slot)) = (temp, ts.get_mut(l)) {
            *slot = temp;
        }
    }
    ts
}

impl Lw<'_> {
    /// `f` run in frame `inner`, the frame around put back after: `f`'s answer and the frame it
    /// left.
    pub(super) fn nested<T>(&mut self, inner: Frame, f: impl FnOnce(&mut Self) -> T) -> (T, Frame) {
        let outer = std::mem::replace(&mut self.f, inner);
        let t = f(self);
        (t, std::mem::replace(&mut self.f, outer))
    }
    /// `f` run with the scope around put back after it.
    pub(super) fn scoped<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let saved = self.scope.clone();
        let t = f(self);
        self.scope = saved;
        t
    }
    /// `f` run under bound test `g`, where there is one.
    pub(super) fn guarded<T>(&mut self, g: Option<Guard>, f: impl FnOnce(&mut Self) -> T) -> T {
        self.scoped(|lw| {
            lw.scope.guards.extend(g);
            f(lw)
        })
    }
    /// The frame lowered so far, a fresh one left in its place.
    pub(super) fn take_frame(&mut self) -> Frame {
        std::mem::replace(&mut self.f, Frame::new(Ty::Unit))
    }
    pub(super) fn temp(&mut self, ty: Ty) -> usize {
        self.f.temp(ty)
    }
    pub(super) fn var(&mut self, v: VarRef) -> Place<Ty> {
        self.f.var(v)
    }
    /// At file scope the checker gives block bindings global rows. A walk
    /// maps its item to a frame local. Keep storage unpacked from that item
    /// in the same frame so ownership can borrow it for the turn. Only follow
    /// fields of mapped bindings: a call temporary has its own lifetime.
    pub(super) fn bind(&mut self, v: VarRef, init: &TExpr) -> Place<Ty> {
        let VarRef::Global(g) = v else {
            return self.var(v);
        };
        if self.rows[g].top || self.f.remapped(&v).is_some() {
            return self.var(v);
        }
        let mut source = init;
        while let TK::Field(base, _) = &source.kind {
            source = base;
        }
        if matches!(&source.kind, TK::Var(x) if self.f.remapped(x).is_some())
            && !init.ty.copied(&cpl_items::fields::fields(self.items))
        {
            return Place::Local(self.region_local(&v, init.span));
        }
        self.var(v)
    }
    /// Refuses `u` at node `span` of the body being lowered: with `refuse_item`, the only way
    /// a refusal is said. An `Unbuilt::Bug` comes here directly, never dropped.
    #[track_caller]
    pub(super) fn refuse(&mut self, u: Unbuilt, span: Span) -> Cause {
        let at = self.scope.off.at(span);
        self.say(at, u)
    }
    /// Refuses `u` at node `e`, unless an error-typed node in `e` already explains it: the
    /// check error that typed that node is the one diagnostic for the cause (recovery.md R4).
    #[track_caller]
    pub(super) fn refuse_node(&mut self, u: Unbuilt, e: &TExpr) -> Cause {
        match explanation(e) {
            Some(cause) => cause,
            None => self.refuse(u, e.span),
        }
    }
    /// Refuses `u` at fn `f`'s declaration, another item than the body being lowered.
    #[track_caller]
    pub(super) fn refuse_item(&mut self, u: Unbuilt, f: FnId) {
        let fd = self.items.f(f);
        let at = fd.span.clone();
        self.say(at, u);
    }
    #[track_caller]
    fn say(&mut self, at: SourceId, u: Unbuilt) -> Cause {
        debug_assert!(!matches!(u, Unbuilt::Bug(_)), "lower: {u}");
        let k = u32::try_from(self.out.errors.len()).expect("a body says fewer than 2^32 things");
        let cause = Cause::Said(DiagRef {
            item: at.item.clone(),
            layer: Layer::Lower,
            k,
        });
        self.out.errors.push(Msg::at(at, Msg::from(u)));
        cause
    }
    pub(super) fn site(&mut self, span: Span) -> Site {
        let at = self.scope.off.at(span);
        let named = self.user(span) || self.library(span);
        self.f.site(at, named)
    }
    /// Whether `span` is in a module of a library `[libs]` names (R11.2.1), not std's: a trap
    /// there names the user's line that reached it, with this one as a note (R09.4.5).
    pub(super) fn library(&self, span: Span) -> bool {
        let module = &self.scope.off.at(span).item.module;
        let root = module.split_once('.').map(|(r, _)| r);
        !self.body.made && root.is_some_and(|r| r != cpl_items::modules::STD)
    }
    /// Whether a trap at `span` names it: it is in the user's file and not in a derived impl.
    pub(super) fn user(&self, span: Span) -> bool {
        !self.body.made && &*self.scope.off.at(span).item.module == cpl_items::modules::PROGRAM
    }
    /// Whether check `n` is kept where the code being lowered is, which the body then reaches:
    /// none where no `with checks(..)` decides it and each instance does (W3c).
    pub(super) fn kept(&mut self, n: CheckName) -> Option<bool> {
        self.asked = self.asked.with(n, true);
        self.scope.keeps.decides(n)
    }
    /// The code `f` writes for a check of `kind` where it is kept (R09.4): as is or nothing
    /// where that is decided here, else under a test each instance decides (`EK::Kept`).
    pub(super) fn checking(
        &mut self,
        kind: CheckKind,
        out: &mut Vec<Stmt<Ty>>,
        f: impl FnOnce(&mut Self, &mut Vec<Stmt<Ty>>),
    ) {
        let Some(n) = kind.name() else {
            return f(self, out);
        };
        match self.kept(n) {
            Some(true) => f(self, out),
            Some(false) => {}
            None => {
                let mut on = Vec::new();
                f(self, &mut on);
                out.push(Stmt::If(kept_test(n), on, Vec::new()));
            }
        }
    }
    /// A value of type `ty` that `f` binds to the temp it is given, with the checks `names`
    /// kept as it is told: once each way for a check the instance decides, as `checking` does.
    pub(super) fn by_kept(
        &mut self,
        names: &[CheckName],
        ty: &Ty,
        site: Site,
        out: &mut Vec<Stmt<Ty>>,
        mut f: impl FnMut(&mut Self, Checks, usize, &mut Vec<Stmt<Ty>>),
    ) -> Expr<Ty> {
        let t = self.temp(ty.clone());
        self.kept_arms(names, Checks::CHECKED, t, out, &mut f);
        Expr {
            site,
            kind: EK::Copy(Place::Local(t)),
            ty: ty.clone(),
        }
    }
    fn kept_arms(
        &mut self,
        names: &[CheckName],
        on: Checks,
        t: usize,
        out: &mut Vec<Stmt<Ty>>,
        f: &mut impl FnMut(&mut Self, Checks, usize, &mut Vec<Stmt<Ty>>),
    ) {
        let Some((&n, rest)) = names.split_first() else {
            return f(self, on, t, out);
        };
        match self.kept(n) {
            Some(k) => self.kept_arms(rest, on.with(n, k), t, out, f),
            None => {
                let (mut kept, mut not) = (Vec::new(), Vec::new());
                self.kept_arms(rest, on, t, &mut kept, f);
                self.kept_arms(rest, on.with(n, false), t, &mut not, f);
                out.push(Stmt::If(kept_test(n), kept, not));
            }
        }
    }
}

/// The test of whether an instance keeps check `n`.
fn kept_test(n: CheckName) -> Expr<Ty> {
    Expr {
        site: 0,
        kind: EK::Kept(cpl_ir::ir::Kepts, n),
        ty: Ty::Bool,
    }
}

/// A lowering of the code `v` is around, at the top level.
pub(super) fn lw<'a>(v: &ItemIn<'a>) -> Lw<'a> {
    Lw {
        items: v.items,
        checked: v.checked,
        infos: v.lambdas,
        rows: v.rows,
        globals: v.globals,
        out: Out::default(),
        body: Body {
            fn_locals: Vec::new(),
            tnames: Vec::new(),
            ttemps: Vec::new(),
            mut_locals: Vec::new(),
            var_locals: Vec::new(),
            in_main: true,
            made: false,
        },
        f: Frame::new(Ty::Unit),
        scope: Scope {
            maker: FuncKey::Main,
            keeps: v.keeps,
            off: nowhere().item,
            guards: Vec::new(),
        },
        lift: Lift::default(),
        seqs: 0,
        asked: Checks::NONE,
    }
}

/// The check error that explains a refusal at `e`: the cause of the first error-typed node in it.
fn explanation(e: &TExpr) -> Option<Cause> {
    let mut cause = None;
    e.each(&mut |x| {
        if let (None, Ty::Error(c)) = (&cause, &x.ty) {
            cause = Some(c.clone());
        }
    });
    cause
}

/// The place of what no item holds: the program's file as a whole.
pub(super) fn nowhere() -> SourceId {
    let program = cpl_items::modules::PROGRAM;
    ItemId::file(FileId::new(program), program.into()).at(Span::default())
}

/// A fn's site tables before its first site: site 0, which has no place.
/// Site 0 is the fn as a whole: where its calls enter and leave, and where compiler-made code is.
pub(super) fn fresh_sites() -> (Vec<SourceId>, Vec<u32>) {
    (vec![nowhere()], vec![0])
}

impl Body {
    /// The facts of body `tf`'s locals as the check left them, read off item declarations `items`.
    pub(super) fn of_body(tf: &TypedFn, items: &dyn Signatures) -> Body {
        let locals: Vec<Ty> = tf.locals.iter().map(|l| l.ty.clone()).collect();
        // R05.10.1: a closure shares `var`s, local heap values and heap parameters with the fn around it.
        let fields = cpl_items::fields::fields(items);
        Body {
            fn_locals: locals,
            tnames: tf.locals.iter().map(|l| l.name.clone()).collect(),
            ttemps: tf.locals.iter().map(|l| l.temp).collect(),
            mut_locals: (tf.locals.iter())
                .map(|l| l.mutable || !l.ty.copied(&fields))
                .collect(),
            var_locals: tf.locals.iter().map(|l| l.mutable).collect(),
            in_main: false,
            made: false,
        }
    }
}

/// The top level's globals: each one's type, with the facts of the binding that made it.
pub(super) fn global_decls(tys: &[Ty], rows: &[Local]) -> Vec<GlobalDecl<Ty>> {
    (tys.iter().cloned().zip(rows))
        .map(|(ty, g)| GlobalDecl {
            ty,
            row: GlobalRow {
                name: g.name.clone(),
                top: g.top,
                mutable: g.mutable,
                temp: g.temp,
                binds: g.binds,
            },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(kind: TK, ty: Ty) -> TExpr {
        let span = Span::new(0, 0);
        TExpr { kind, ty, span }
    }

    #[test]
    fn a_refusal_over_an_error_typed_node_is_explained() {
        let int = |n| Box::new(node(TK::Int(n), Ty::Int));
        let clean = node(TK::Bin(BinOp::Add, int(1), int(2)), Ty::Int);
        assert!(explanation(&clean).is_none());
        let at = nowhere();
        let bad = Box::new(node(TK::Error, Ty::Error(Cause::Parse(at.clone()))));
        let deep = node(
            TK::Neg(Box::new(node(TK::Bin(BinOp::Add, int(1), bad), Ty::Int))),
            Ty::Int,
        );
        let Some(Cause::Parse(got)) = explanation(&deep) else {
            panic!("the error-typed node's cause explains the refusal");
        };
        assert_eq!(got, at);
    }
}
