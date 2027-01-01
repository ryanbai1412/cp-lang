//! A lambda lifted to a fn of its own: what it reads from around it, its own local table, and
//! the value that makes it.
use super::*;

/// How a closure holds a capture: its value, the address of a binding of the fn around it, or
/// the address a capture of that fn already holds.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Cap {
    Value,
    Move,
    Addr,
    Ptr,
}

/// A capture: what it stands for, its place in the fn around, its type and how it is held.
type Capture = (VarRef, Place<Ty>, Ty, Cap);

impl Lw<'_> {
    /// A nested fn named as a value: in its own body or its group's, or above its statement.
    pub(super) fn itself(&mut self, e: &TExpr, site: Site, id: &LambdaId) -> Expr<Ty> {
        let mk = |kind| at(e, site, kind);
        if let Some((_, caps)) = (self.lift.selves.last()).filter(|(group, _)| group.contains(id)) {
            return mk(EK::MakeClosure(caps.clone()));
        }
        // A nested fn used above its statement: made here from what its group reads, all
        // of it set by now (R06.1.7).
        if let Some(vars) = self.lift.group_free.get(id).cloned() {
            let moving = self.infos.get(id).is_some_and(|i| i.moving);
            let caps = self.captured(vars.iter(), |_| moving);
            return mk(EK::MakeClosure(self.capture_args(caps)));
        }
        self.refuse_node(Unbuilt::LambdaNamesOuter, e);
        mk(EK::Intr(Intr::Unset, vec![], 0))
    }
    /// A lambda's value: its lifted fn's closure over the locals it captures.
    pub(super) fn closure(
        &mut self,
        id: LambdaId,
        params: &[usize],
        body: &TExpr,
        e: &TExpr,
    ) -> Expr<Ty> {
        let caps = self.lambda(id, params, body, e);
        super::expr::at(e, self.site(e.span), EK::MakeClosure(caps))
    }
    /// Lifts a lambda to a function of its own. Returns the locals it captures, by value.
    pub(super) fn lambda(
        &mut self,
        id: LambdaId,
        params: &[usize],
        body: &TExpr,
        node: &TExpr,
    ) -> Vec<Expr<Ty>> {
        let infos = self.infos;
        let info = &infos[&id];
        let moving = info.moving;
        let (used, bound) = self.reads(id, info, body);
        let param_refs: Vec<VarRef> = (params.iter())
            .map(|p| {
                if self.body.in_main {
                    VarRef::Global(*p)
                } else {
                    VarRef::Local(*p)
                }
            })
            .collect();
        let caps = self.captured(
            used.iter()
                .filter(|v| !bound.contains(v) && !param_refs.contains(v)),
            |v| moving || info.takes.contains(v),
        );
        let (inner, fparams) = self.lambda_frame(info, &caps, &param_refs, &bound, node);
        if info.generic.is_some() {
            for v in param_refs.iter().chain(&bound) {
                self.f.retire(*v);
            }
        }
        let itself = (caps.iter())
            .map(|(key, _, ty, _)| Expr {
                site: 0,
                kind: EK::Copy(Place::Local(inner.local_of(key))),
                ty: ty.clone(),
            })
            .collect();
        let group = if info.group.is_empty() {
            vec![id]
        } else {
            info.group.clone()
        };
        self.lift.selves.push((group, itself));
        let (stmts, done) = self.lambda_body(inner, &info.ret, body);
        // free_vars includes bindings inside nested lambdas. The innermost
        // frame finishes first and owns the binding. Captures never own it.
        for var in &bound {
            self.out
                .lambda_locals
                .entry(*var)
                .or_insert_with(|| (id, done.local_of(var)));
        }
        let head = Head {
            key: FuncKey::Lambda(id),
            name: self.lambda_name(id),
            params: fparams,
            n_captures: caps.len(),
            body: stmts,
            ret: info.ret.clone(),
            // A recipe runs its consumer synchronously inside each yield. The
            // producer still holds the bindings, including any storage in a key,
            // for that whole turn (R05.9.2).
            region: info.yields.clone().map(|t| (Hands::Lent, t)),
            written: self.user(body.span),
            maker: Some(self.scope.maker.clone()),
            shown: "lambda".into(),
            guards: self.scope.guards.clone(),
            owned_result: info.owned,
            moving: info.moving,
            fast: None,
            named: Named::Around,
        };
        let lifted = done.into_func(&self.body, self.rows, head);
        self.out.lambdas.push(lifted);
        self.capture_args(caps)
    }
    /// What a lambda's body reads from around it, and the locals it binds itself.
    fn reads(
        &self,
        id: LambdaId,
        info: &LambdaInfo,
        body: &TExpr,
    ) -> (BTreeSet<VarRef>, BTreeSet<VarRef>) {
        let mut used = BTreeSet::new();
        let mut bound: BTreeSet<VarRef> = BTreeSet::new();
        free_vars(body, self.body.in_main, &mut used, &mut bound);
        used.extend(self.lift.group_free.get(&id).into_iter().flatten().copied());
        // A nested fn this lambda names, outside its own group, is rebuilt here from what that
        // fn's group reads, so the lambda holds those too.
        let mut named = Vec::new();
        body.each(&mut |x| {
            if let TK::Itself(g) = x.kind {
                named.push(g);
            }
        });
        cpl_ir::order::sort_in(&mut named, self.items as &dyn cpl_items::views::Items);
        named.dedup();
        for g in named
            .iter()
            .filter(|g| **g != id && !info.group.contains(g))
        {
            used.extend(self.lift.group_free.get(g).into_iter().flatten().copied());
        }
        (used, bound)
    }
    /// The lambda's own local table: captures first, then parameters, then the locals its body
    /// binds. Returns it with the lambda's parameters, captures first.
    fn lambda_frame(
        &mut self,
        info: &LambdaInfo,
        caps: &[Capture],
        param_refs: &[VarRef],
        bound: &BTreeSet<VarRef>,
        node: &TExpr,
    ) -> (Frame, Vec<(usize, Mode)>) {
        let mut inner = Frame::new(info.ret.clone());
        let mut fparams = Vec::new();
        for (key, _, ty, cap) in caps {
            let l = inner.capture(*key, ty.clone(), matches!(cap, Cap::Addr | Cap::Ptr));
            fparams.push((l, Mode::Read));
        }
        for (p, pty) in param_refs.iter().zip(&info.params) {
            let (pty, lent) = match pty {
                Ty::Mut(t) => (&**t, Mode::Mut),
                t => (t, Mode::Read),
            };
            let l = inner.temp(pty.clone());
            inner.map(*p, l);
            fparams.push((l, lent));
        }
        for b in bound {
            let l = inner.temp(self.bound_ty(b, node));
            inner.map(*b, l);
        }
        (inner, fparams)
    }
    /// The type of a local a lambda's body binds: it keeps the number the checker gave it, in
    /// a fn or at top level. A refusal is placed at the lambda, `node`.
    fn bound_ty(&mut self, b: &VarRef, node: &TExpr) -> Ty {
        match b {
            VarRef::Local(i) => match self.body.fn_locals.get(*i) {
                Some(t) => t.clone(),
                None => Ty::Error(self.refuse_node(Unbuilt::LambdaMakesLambda, node)),
            },
            VarRef::Global(i) => match self.rows.get(*i) {
                Some(g) => g.ty.clone(),
                None => Ty::Error(self.refuse_node(Unbuilt::LambdaMakesLambda, node)),
            },
            VarRef::Named(_) => {
                let what = "a const bound in a body".to_string();
                Ty::Error(self.refuse(Unbuilt::Bug(what), node.span))
            }
        }
    }
    /// The lambda's body lowered on `inner`; returns it with the frame, finished.
    fn lambda_body(&mut self, inner: Frame, ret: &Ty, body: &TExpr) -> (Vec<Stmt<Ty>>, Frame) {
        self.nested(inner, |lw| {
            let mut stmts = Vec::new();
            let v = lw.expr(body, &mut stmts);
            lw.lift.selves.pop();
            if ends(&stmts) {
            } else if *ret != Ty::Unit {
                let v = returned(&mut lw.f, v, &mut stmts);
                stmts.push(Stmt::Return(Some(v)));
            } else {
                lw.effect(v, &mut stmts);
            }
            stmts
        })
    }
    fn lambda_name(&self, id: LambdaId) -> String {
        match id.owner {
            BodyOf::Fn(f) => format!("lambda{}_{}_{}", self.items.fn_place(f), id.copy, id.n),
            BodyOf::Top(t) => format!("lambda_t{}_{}_{}", t.0, id.copy, id.n),
            BodyOf::Const(c) => format!("lambda_c{}_{}_{}", c.0, id.copy, id.n),
        }
    }
}
