//! Lambdas: pattern parameters, unpacking a tuple or record argument, generators of tests (R06.1).
use super::call::CallArg;
use super::expr::block;
use super::*;
use crate::DomId;
use cpl_base::ids::NodeId;
use cpl_base::unbuilt::Unbuilt;
use cpl_ty::walk::Part;
impl<'a> Infer<'a> {
    /// The key of the next domain this body declares (R02.9.2).
    pub(super) fn dom_key(&mut self) -> DomId {
        let nth = self.next_made(super::Table::Domain);
        let fn_at = match self.b.decl {
            Some(_) => self.sticky.fn_at,
            None => cpl_ty::ty::FnAt::Statements,
        };
        DomId {
            item: self.b.item.clone(),
            body: Some(crate::DomBody {
                fn_at,
                copy: self.copies.copy,
            }),
            nth,
        }
    }
    /// The body being checked, which owns what it makes.
    pub(super) fn body_of(&self) -> cpl_ty::ty::BodyOf {
        use cpl_ty::ty::BodyOf;
        match (self.b.konst, self.b.decl) {
            (Some(c), _) => BodyOf::Const(c),
            (None, Some(f)) => BodyOf::Fn(f),
            (None, None) => BodyOf::Top(self.top_owner()),
        }
    }
    /// The number of the top-level item being checked, which owns what its statements make.
    pub(super) fn top_owner(&self) -> cpl_base::ids::ItemNo {
        cpl_base::ids::ItemNo::of_key(0, &self.b.item)
    }
    /// What `body_of` has made of table `t`: a fn copy's own, or a top-level item's.
    fn made(&mut self, t: super::Table) -> &mut u32 {
        let made = match self.b.decl.is_none() && self.b.konst.is_none() {
            true => self.sticky.top_made.entry(self.top_owner()).or_default(),
            false => &mut self.sticky.made,
        };
        &mut made[t as usize]
    }
    /// The place the next id of table `t` takes among `body_of`'s.
    pub(super) fn next_made(&mut self, t: super::Table) -> u32 {
        let n = self.made(t);
        *n += 1;
        *n - 1
    }
    /// The place among this body's domains the next one it declares takes.
    pub(super) fn dom_nth(&self) -> u32 {
        let made = match self.b.decl.is_none() && self.b.konst.is_none() {
            true => self.sticky.top_made.get(&self.top_owner()).copied(),
            false => Some(self.sticky.made),
        };
        made.unwrap_or_default()[super::Table::Domain as usize]
    }
    /// A call passing sets: each set it passes also holds what the callee adds to it, which
    /// the callee's answer's `adds.params` say and link reads per instance.
    pub(super) fn set_call(&mut self, f: &FnRef) {
        for (slot, s) in f.sets.iter().enumerate() {
            let n = self.next_made(super::Table::Added);
            let at = AddedId {
                owner: self.body_of(),
                copy: self.copies.copy,
                n,
            };
            self.sticky.added.insert(at, (f.clone(), slot));
            self.sticky.records.1.push(at);
            let m = Member::Sub(SetTy::AddedAt(at));
            match self.shallow_set(s) {
                SetTy::Var(v) => {
                    self.own_set(v);
                    self.log_set(v);
                    if let super::SetVar::Root(ms) = &mut self.b.solver.sets[v] {
                        ms.push(m);
                    }
                }
                SetTy::Param(j) => {
                    if let Some(g) = self.b.decl {
                        self.param_add((g, j), [m]);
                    }
                }
                SetTy::Global(g, k) => self.global_add((g, k), [m]),
                _ => {}
            }
        }
    }
    /// Each global's fn-value sets, made that global's own (`SetTy::Global`) once the top level
    /// is checked: a body checked later adds to one in its answer's `adds.globals`, so it
    /// changes no other body's types and each body is typed once it is checked.
    pub(super) fn own_global_sets(&mut self) {
        for g in 0..self.tops.globals.len() {
            let mut sets = Vec::new();
            self.sets_in(&self.tops.globals[g].ty.clone(), &mut sets);
            for (k, s) in sets.into_iter().enumerate() {
                if let SetTy::Var(r) = self.shallow_set(&s) {
                    let was = std::mem::replace(
                        &mut self.b.solver.sets[r],
                        super::SetVar::Bound(SetTy::Global(g, k)),
                    );
                    if let super::SetVar::Root(ms) = was {
                        self.global_add((g, k), ms);
                    }
                }
            }
        }
    }
    /// Each global's type written out once the top level closes, so a body reads the top
    /// level's answer, not its variables. One left open stays as it is: no later body solves it.
    pub(super) fn settle_globals(&mut self) {
        for g in 0..self.tops.globals.len() {
            let t = self.tops.globals[g].ty.clone();
            if super::unify::ground(&self.followed(&t)) {
                self.tops.globals[g].ty = self.zonk(&t);
            }
        }
    }
    /// `ms` join what fn `k.0`'s set parameter `k.1` holds, as this body gives them.
    pub(super) fn param_add(&mut self, k: (FnId, usize), ms: impl IntoIterator<Item = Member>) {
        let at = self.sticky.body_adds.0.entry(k).or_default();
        let had = at.len();
        at.extend(ms);
        if self.b.solver.trials > 0 {
            self.b
                .solver
                .undo
                .push(super::solver::Undo::ParamAdd(k, had));
        }
    }
    /// `ms` join what global `k.0`'s fn-value set `k.1` holds, as this body gives them.
    pub(super) fn global_add(&mut self, k: (usize, usize), ms: impl IntoIterator<Item = Member>) {
        let at = self.sticky.body_adds.1.entry(k).or_default();
        let had = at.len();
        at.extend(ms);
        if self.b.solver.trials > 0 {
            self.b
                .solver
                .undo
                .push(super::solver::Undo::GlobalAdd(k, had));
        }
    }
    /// What the body at hand recorded for the whole program, written out as it closes: its
    /// lambdas' types, its calls' sets, and the members it gave fns' and globals' sets. No later
    /// body solves its variables (`next_foreign_binds`), so these are final once it closes.
    pub(super) fn settle_records(&mut self) {
        let (lambdas, calls) = std::mem::take(&mut self.sticky.records);
        for id in lambdas {
            let Some(mut l) = self.sticky.lambdas.remove(&id) else {
                continue;
            };
            l.params = l.params.iter().map(|t| self.zonk(t)).collect();
            l.ret = self.zonk(&l.ret);
            l.yields = l.yields.as_ref().map(|t| self.zonk(t));
            self.sticky.lambdas.insert(id, l);
        }
        for at in calls {
            if let Some((f, slot)) = self.sticky.added.remove(&at) {
                let f = self.zonk_fnref(&f);
                self.sticky.added.insert(at, (f, slot));
            }
        }
        // The body's own members written out first: that is its answer, and the program's sets
        // take it as one more body's, never by a write into another's.
        let (fns, globals) = std::mem::take(&mut self.sticky.body_adds);
        let mut fns: Vec<_> = fns.into_iter().collect();
        fns.sort_unstable_by_key(|((f, j), _)| (self.items.fn_place(*f), *j));
        for (k, ms) in fns {
            let ms = SetTy::Closed(self.written_members(ms));
            self.sticky.adds.params.insert(k, ms);
        }
        let mut globals: Vec<_> = globals.into_iter().collect();
        globals.sort_unstable_by_key(|(k, _)| *k);
        for (k, ms) in globals {
            let ms = SetTy::Closed(self.written_members(ms));
            self.sticky.adds.globals.insert(k, ms);
        }
    }
    /// `ms` as one set written out: each closure's types solved, the sets they name flattened.
    pub(super) fn written_members(&mut self, ms: Vec<Member>) -> Vec<Member> {
        let v = self.new_set();
        let SetTy::Var(i) = v else {
            return ms;
        };
        self.b.solver.sets[i] = super::SetVar::Root(ms);
        match self.zonk_set(&v) {
            SetTy::Closed(out) => out,
            _ => Vec::new(),
        }
    }
    /// The fn-value sets of `t`, in order.
    fn sets_in(&self, t: &Ty, out: &mut Vec<SetTy>) {
        self.shallow(t).each_part(&mut |p| match p {
            Part::Ty(t) => self.sets_in(t, out),
            Part::Set(s) => out.push(s.clone()),
        });
    }
    pub(super) fn new_lambda(&mut self, info: LambdaInfo) -> LambdaId {
        let n = self.next_made(super::Table::Lambda);
        let id = LambdaId {
            owner: self.body_of(),
            copy: self.copies.copy,
            n,
        };
        self.sticky.lambdas.insert(id, info);
        self.sticky.records.0.push(id);
        id
    }
    /// An unwritten parameter's type is the expected one; a variable nothing fixes by the end of
    /// the body is an `Int` (R08.2.11).
    fn unwritten_param(&mut self, t: &Ty) -> Ty {
        if matches!(self.shallow_ref(t), Ty::Var(_)) {
            self.b.close.default_int.push(t.clone());
        }
        t.clone()
    }
    /// A tests form's test: `x => x > 1`, or `t => t` when the generator's elements are tests.
    pub(super) fn test_lambda(
        &mut self,
        each: Option<(next::Pattern, next::Expr)>,
        want: Option<&Ty>,
        span: Span,
    ) -> TExpr {
        let (pat, body) = match each {
            Some((pat, test)) => (Some(pat), LamBody::Arm(next::ArmBody::Expr(test))),
            None => {
                let same = move |cx: &mut Infer, args: Vec<TExpr>, _: &Ty| {
                    args.into_iter()
                        .next()
                        .unwrap_or_else(|| cx.unsaid_node(span))
                };
                (None, LamBody::Built(Box::new(same)))
            }
        };
        let param = LamParam {
            pat,
            ty: None,
            mutable: false,
        };
        self.lambda(vec![param], None, body, want, span)
    }
    /// A lambda made from its parameters, result and body (R06.1): a written `(a, b) => e`, a
    /// nested `fn`, or a fn value the checker makes (`xs.map(bump)`).
    pub(super) fn lambda(
        &mut self,
        params: Vec<LamParam>,
        ret_ty: Option<Want<'_>>,
        body: LamBody<'_, 'a>,
        want: Option<&Ty>,
        span: Span,
    ) -> TExpr {
        let (moving, fence) = self.fence();
        let v = self.lambda_of(moving, params, ret_ty, body, want, span);
        self.unfence(fence);
        v
    }
    /// What a lambda's body does not share with the body around it, set aside while it is
    /// checked: its own result, and no generator, lender or loop of the outer body's.
    fn fence(&mut self) -> (bool, Fence) {
        let (moving, move_floor) = self.enter_move();
        let fence = Fence {
            ret: self.b.env.ret.clone(),
            region: self.b.env.region.take(),
            loops: std::mem::take(&mut self.b.env.loops),
            loop_frames: std::mem::take(&mut self.b.env.loop_frames),
            move_floor,
            selves: self.b.nest.selves.len(),
        };
        (moving, fence)
    }
    fn unfence(&mut self, f: Fence) {
        self.b.env.ret = f.ret;
        self.b.env.region = f.region;
        self.b.env.loops = f.loops;
        self.b.env.loop_frames = f.loop_frames;
        self.b.nest.move_floor = f.move_floor;
        self.b.nest.selves.truncate(f.selves);
    }
    fn lambda_of(
        &mut self,
        moving: bool,
        params: Vec<LamParam>,
        ret_ty: Option<Want<'_>>,
        body: LamBody<'_, 'a>,
        want: Option<&Ty>,
        span: Span,
    ) -> TExpr {
        let mk = |kind, ty| TExpr { kind, ty, span };
        let me = self.b.nest.recur.take();
        let pre = self.b.nest.nested.take();
        let nested = pre.and(me.clone());
        // A lambda passed where `?(A -> R)` is wanted is that fn, made `Some` by the coercion (R02.4.2).
        let expected = want.map(|w| {
            let w = self.shallow(w);
            match self.optional_of(&w).map(|t| self.shallow(&t)) {
                Some(f @ Ty::Fn(..)) => f,
                _ => w,
            }
        });
        // Given to a type parameter a trait bounds, the lambda is the fn type an impl of it targets.
        let expected = match expected {
            Some(Ty::Var(v)) => self.fn_impl_for(v, params.len()).or(Some(Ty::Var(v))),
            e => e,
        };
        // Given to a type parameter nothing else fixes, unwritten parameters are `Int`s, as a
        // literal is (R08.2.11).
        let open = self.open_var(expected.as_ref());
        let (eps, er) = match &expected {
            Some(Ty::Fn(ps, r, _)) => (Some(ps.clone()), Some(r.result().clone())),
            _ if open.is_some() => (Some(vec![Ty::Int; params.len()]), None),
            _ => (None, None),
        };
        // `(a, b) => ..` passed as a fn of one tuple or record means `((a, b)) => ..` (R06.1.4):
        // one parameter, whose parts the patterns take.
        let mut params = params;
        let mut parts_of_one = None;
        if let Some([one]) = eps.as_deref() {
            if params.len() > 1 && params.iter().all(|p| p.ty.is_none() && p.pat.is_some()) {
                match self.parts(one) {
                    Some(fields) if fields.len() == params.len() => {
                        let pats: Vec<next::Pattern> =
                            params.drain(..).filter_map(|p| p.pat).collect();
                        parts_of_one = Some(pats);
                        params = vec![LamParam {
                            pat: None,
                            ty: None,
                            mutable: false,
                        }];
                    }
                    Some(fields) => {
                        let code = cpl_diag::codes::WRONG_ARG_COUNT;
                        let (k, n) = (params.len(), fields.len());
                        let said = self.fail(span, Msg::verdict(code, format!("this lambda takes {k} parameters; the value it is passed has {n} parts")));
                        return mk(TK::Error, Ty::Error(said));
                    }
                    None => {}
                }
            }
        }
        self.b.env.scopes.push(HashMap::new());
        let (mut ids, mut ptys, mut vals) = (Vec::new(), Vec::new(), Vec::new());
        // A pattern parameter is a slot of its own; the body opens by taking it apart (R06.1.3).
        let mut opens = Vec::new();
        let (erred, arity) = self.lambda_erred(eps.as_deref(), params.len(), &expected, want, span);
        for (i, p) in params.iter().enumerate() {
            let at = p.pat.as_ref().map_or(span, |q| self.at(q));
            let (name, opened) = match &p.pat {
                Some(next::Pattern::Path(pp)) => match super::pattern::bind_name(pp) {
                    Some(n) => (Some(n.clone()), None),
                    None => {
                        self.err(span, Unbuilt::LambdaParam);
                        continue;
                    }
                },
                Some(next::Pattern::Wildcard(_)) | None => (None, None),
                Some(
                    q @ (next::Pattern::Tuple(_)
                    | next::Pattern::Record(_)
                    | next::Pattern::Paren(_)),
                ) => (None, Some(q.clone())),
                Some(_) => {
                    self.err(span, Unbuilt::LambdaParam);
                    continue;
                }
            };
            let ty = match (p.ty.clone(), eps.as_ref().and_then(|ps| ps.get(i))) {
                (Some(t), _) => t,
                (None, Some(t)) => self.unwritten_param(t),
                (None, None) => {
                    self.unknown_param(name.as_ref().map_or("_", |n| n.text()), span, &erred)
                }
            };
            // A `mut` parameter's place is the caller's: its signature says so, its body sees `T`.
            let ty = match self.shallow(&ty) {
                Ty::Mut(t) => *t,
                _ => ty,
            };
            ptys.push(match p.mutable {
                true => Ty::Mut(Box::new(ty.clone())),
                false => ty.clone(),
            });
            let var = match &name {
                Some(n) => self.bind_named(n, ty.clone()),
                None => self.temp("$param", ty.clone()),
            };
            ids.extend(Self::bound_slot(var));
            let read = TExpr {
                kind: TK::Var(var),
                ty,
                span: at,
            };
            if let Some(q) = opened {
                opens.push((q, read.clone()));
            }
            vals.push(read);
        }
        let ret_ty = ret_ty.map(|w| (w.ty.clone(), w.why));
        let (ret, why) = ret_ty.unwrap_or_else(|| (self.open_ret(er, span), Why::Open));
        self.b.env.ret = super::Ret::new(ret.clone(), why);
        // The body sees its own signature, so a lambda bound by `let` can call itself (R06.2.3).
        // A nested `fn` was made before its block was checked; it also sees its siblings.
        let (id, group) = self.lambda_id(pre, &ptys, &ret);
        let depth = self.b.env.scopes.len();
        if let Some(name) = me {
            self.b.nest.selves.push((name, id, depth));
        }
        for (_, name, sib) in &self.b.nest.group {
            if let Some(name) = name.as_ref().filter(|_| *sib != id && group.contains(sib)) {
                self.b.nest.selves.push((name.clone(), *sib, depth));
            }
        }
        let mut pre = Vec::new();
        for (q, read) in opens {
            self.let_pattern(&q, false, read, &mut pre);
        }
        if let (Some(pats), Some(whole)) = (parts_of_one, vals.first().cloned()) {
            let tys = self
                .field_tys(&whole.ty)
                .map(|(_, t)| t)
                .unwrap_or_default();
            for (k, q) in pats.iter().enumerate() {
                let ty = tys
                    .get(k)
                    .cloned()
                    .unwrap_or_else(|| Ty::Error(self.unsaid(span)));
                let kind = TK::Field(Box::new(whole.clone()), k);
                let at = self.at(q);
                self.let_pattern(q, false, TExpr { kind, ty, span: at }, &mut pre);
            }
        }
        // A body that ends in `return` has no value of its own to give the result.
        // Where a `()` result is wanted the body is a statement, as a `fn`'s is:
        // `(mut d, e) => d.unite(e.0, e.1)` drops `unite`'s `Bool` (R01.8.1, R06.4.8).
        let unit = self.shallow(&ret) == Ty::Unit && body.bare_try().is_none() && !body.is_block();
        // A nested `fn` whose body can end without its value is that error (E0409).
        let falls = match (nested.as_ref(), body.falls_through(&|n| self.traps(n))) {
            (Some(name), Some(end)) => self.falls_through(name, end, &ret),
            _ => false,
        };
        let never = body.never_ends(&|n| self.traps(n));
        let before = open.map(|v| (v, self.mark()));
        let b = match unit || falls {
            true => self.lambda_effect(body, vals, &ret, span),
            false => self.lambda_value(body, vals, Want::new(&ret, why), span),
        };
        let b = match &b.kind {
            _ if unit || falls => b,
            TK::Block(ss, None) if matches!(ss.last(), Some(TStmt::Return(_))) || never => b,
            _ => self.coerce(b, &ret, why),
        };
        let b = self.no_int_default(before, span, b);
        let b = block(pre, b);
        self.close_scope(span);
        let written = (self.sticky.lambdas.get_mut(&id))
            .map_or_else(Vec::new, |l| std::mem::take(&mut l.written));
        self.sticky.lambdas.insert(
            id,
            LambdaInfo {
                params: ptys,
                ret,
                owner: self.b.decl,
                group,
                yields: None,
                written,
                moving,
                owned: false,
            },
        );
        let lambda = TK::Lambda {
            id,
            params: ids,
            body: Box::new(b),
        };
        arity.map_or_else(
            || mk(lambda, self.lambda_ty(id)),
            |c| Self::error_said(span, c),
        )
    }
    /// The error a lambda's unwritten parameters hold: its wanted type's, or, when it takes a
    /// different number of parameters than the fn type it is given, that one error, said here,
    /// which the lambda then is (K5: one diagnostic, never one per parameter as well).
    fn lambda_erred(
        &mut self,
        eps: Option<&[Ty]>,
        k: usize,
        expected: &Option<Ty>,
        want: Option<&Ty>,
        span: Span,
    ) -> (Option<Cause>, Option<Cause>) {
        let fn_ty = expected.as_ref().filter(|f| matches!(f, Ty::Fn(..)));
        let arity = (eps.zip(fn_ty))
            .filter(|(ps, _)| ps.len() != k)
            .map(|(ps, f)| {
                let (n, shown) = (ps.len(), self.show(f));
                let text = format!("this lambda takes {k} parameters; `{shown}` takes {n}");
                self.fail(span, Msg::verdict(cpl_diag::codes::WRONG_ARG_COUNT, text))
            });
        (
            arity
                .clone()
                .or_else(|| want.and_then(|w| self.top_error(w))),
            arity,
        )
    }
    /// A lambda's body run for its effects, its value dropped.
    fn lambda_effect(
        &mut self,
        body: LamBody<'_, 'a>,
        vals: Vec<TExpr>,
        ret: &Ty,
        span: Span,
    ) -> TExpr {
        self.scoped_block(span, |cx, out| {
            match body {
                LamBody::Arm(next::ArmBody::Expr(e)) | LamBody::Fn(next::FnBody::Expr(e)) => {
                    cx.expr_stmt(&e, out)
                }
                LamBody::Arm(next::ArmBody::Stmt(s)) => cx.stmt(&s, out),
                LamBody::Arm(next::ArmBody::Block(b)) | LamBody::Fn(next::FnBody::Block(b)) => {
                    let e = cx.block(&b, None);
                    out.push(TStmt::Expr(e));
                }
                LamBody::Built(f) => {
                    let e = f(cx, vals, ret);
                    out.push(TStmt::Expr(e));
                }
                LamBody::Ready(e) => out.push(TStmt::Expr(*e)),
            }
            None
        })
    }
    /// A lambda's body checked as its result.
    fn open_ret(&mut self, er: Option<Ty>, span: Span) -> Ty {
        er.unwrap_or_else(|| self.new_ty(VarKind::Lambda, span))
    }

    fn lambda_value(
        &mut self,
        body: LamBody<'_, 'a>,
        vals: Vec<TExpr>,
        want: Want<'_>,
        span: Span,
    ) -> TExpr {
        let ret = want.ty;
        // A result still to infer reads an entry the body made as its value, as a list's
        // element does (decision 814): `j => xs.map(f).min()!` gives the minimum, while
        // `x => x` keeps the entry it was given. A `return` of a value shares the body's
        // result, so a body that returns one reads nothing.
        let open = matches!(self.shallow_ref(ret), Ty::Var(_));
        let inner = match open {
            true => self.new_ty(VarKind::Lambda, span),
            false => ret.clone(),
        };
        self.b.env.ret.0 = inner.clone();
        let want = Some(Want::new(&inner, want.why));
        let v = match body {
            LamBody::Arm(b) => self.arm_body(&b, want),
            LamBody::Fn(next::FnBody::Block(b)) => self.block(&b, want),
            LamBody::Fn(next::FnBody::Expr(e)) => self.expr_for(&e, want),
            LamBody::Built(f) => return f(self, vals, ret),
            LamBody::Ready(e) => return *e,
        };
        match open {
            true => self.read_result(v, &inner, ret),
            false => v,
        }
    }
    /// A declared fn passed where a fn of fewer parameters is wanted: its defaults fill the rest,
    /// so `xs.map(bump)` is `xs.map(x => bump(x))` (R06.1.8); or where one taking an entry is.
    pub(super) fn filled(
        &mut self,
        n: &str,
        want: Option<&Ty>,
        span: Span,
        id: Option<NodeId>,
    ) -> Option<TExpr> {
        let Some(Ty::Fn(ps, ..)) = want.map(|w| self.shallow(w)) else {
            return None;
        };
        let f = (self.fn_named(self.b.module, n)).filter(|_| self.lookup(n).is_none())?;
        // A fn given where its parameter is wanted as an entry reads the entry as its value:
        // `(0..h).find(p).map(probe)` with `probe(r: Int)` (decision 814).
        let reads = |cx: &Self| ps.iter().any(|p| cx.reads_by_coerce(&cx.zonk(p)));
        let fd = self.items.f(f);
        let fewer =
            fd.params.len() > ps.len() && fd.params[ps.len()..].iter().all(|p| p.default.is_some());
        if !fewer && !(fd.params.len() == ps.len() && reads(self)) {
            return None;
        }
        Some(self.forwarding(n, ps.len(), want, (span, id)))
    }
    /// `(a, ..) => n(a, ..)`: a lambda of `k` parameters that calls the fn `n` with them; the
    /// name at `span`, its token `id` when written, resolves to the fn that call takes.
    fn forwarding(
        &mut self,
        n: &str,
        k: usize,
        want: Option<&Ty>,
        (span, id): (Span, Option<NodeId>),
    ) -> TExpr {
        let params = (0..k)
            .map(|_| LamParam {
                pat: None,
                ty: None,
                mutable: false,
            })
            .collect();
        let name = n.to_string();
        let body = move |cx: &mut Infer<'a>, xs: Vec<TExpr>, ret: &Ty| {
            let args: Vec<CallArg> = (xs.into_iter())
                .map(|x| CallArg::held(None, x, span))
                .collect();
            cx.call_named(CalleeName { name: &name, id }, &[], &args, span, Some(ret))
        };
        self.lambda(params, None, LamBody::Built(Box::new(body)), want, span)
    }

    /// An unwritten parameter nothing gives a type: an error's when one is wanted, else said.
    fn unknown_param(&mut self, shown: &str, span: Span, erred: &Option<Cause>) -> Ty {
        let cause = erred.clone().unwrap_or_else(|| {
            let what =
                format!("the type of `{shown}` is not known here; write `({shown}: T) => ...`");
            self.fail(
                span,
                Msg::verdict(cpl_diag::codes::INFERENCE_NEEDS_ANNOTATION, what),
            )
        });
        Ty::Error(cause)
    }
    pub(super) fn lambda_ty(&self, id: LambdaId) -> Ty {
        let targs = (0..self.b.generics.len()).map(Ty::Param).collect();
        let sets = (0..self.b.solver.params).map(SetTy::Param).collect();
        Ty::Clo(Box::new(CloRef::Lambda(id, targs, sets)))
    }

    /// `n` inside the body of the lambda `let n = ...` binds, unless something inside shadows it.
    pub(super) fn itself(&self, n: &str, span: Span) -> Option<TExpr> {
        let &(_, id, depth) = self.b.nest.selves.iter().rev().find(|s| s.0 == n)?;
        if self.b.env.scopes[depth - 1..]
            .iter()
            .any(|s| s.contains_key(n))
        {
            return None;
        }
        Some(TExpr {
            kind: TK::Itself(id),
            ty: self.lambda_ty(id),
            span,
        })
    }

    /// A fn item named where a fn of fewer parameters is wanted, each one it leaves out defaulted
    /// or variadic: `(a, ..) => f(a, ..)`, so a call through the value fills the rest from their
    /// defaults (R06.1.5) and gives a variadic none, as `max` passed as `(T, T) -> T`.
    pub(super) fn defaulted_fn_value(
        &mut self,
        n: &str,
        (span, id): (Span, Option<NodeId>),
        want: Option<&Ty>,
    ) -> Option<TExpr> {
        let Ty::Fn(ps, ..) = self.shallow_ref(want?) else {
            return None;
        };
        let d = self
            .fn_named(self.b.module, n)
            .filter(|_| self.declared(n))?;
        let fd = self.items.f(d);
        // A read-only `[K]T` parameter is a template: each call through the value is a direct
        // call that fills it (R07.5.11).
        let template = fd.params.iter().any(|p| p.indexed.is_some());
        let rest = fd
            .params
            .get(ps.len()..)
            .filter(|r| template || !r.is_empty())?;
        if !rest.iter().all(|p| p.default.is_some() || p.variadic)
            || fd.params[..ps.len()].iter().any(|p| p.variadic)
        {
            return None;
        }
        Some(self.forwarding(n, ps.len(), want, (span, id)))
    }

    /// The fields a lambda's parameters take apart when it is passed as a fn of one value of
    /// this type: a tuple's positions, a record's fields, or the fields of a struct a tuple
    /// pattern opens, in order (R06.1.4, R02.5.5).
    fn parts(&mut self, t: &Ty) -> Option<Vec<String>> {
        let Ty::Struct(d, ..) = self.shallow(t) else {
            return None;
        };
        let s = self.items.s(d);
        let names = self.field_names(d);
        let positional = (names.iter().enumerate()).all(|(k, n)| *n == format!("_{k}"));
        (positional || s.record || self.tuple_opens(d)).then_some(names)
    }
}

/// One parameter of a lambda being made: what binds it (`None` for a slot only a made body
/// reads), its type when it is known, and whether it is `mut`.
pub(super) struct LamParam {
    pub pat: Option<next::Pattern>,
    pub ty: Option<Ty>,
    pub mutable: bool,
}

/// A lambda body the checker makes from its parameters' values and the result wanted.
pub(super) type Builder<'b, 'a> = Box<dyn FnOnce(&mut Infer<'a>, Vec<TExpr>, &Ty) -> TExpr + 'b>;

/// A lambda's body: a written arm (`x => e`), a nested fn's, or one the checker makes from
/// the parameters' values and the result wanted.
pub(super) enum LamBody<'b, 'a> {
    Arm(next::ArmBody),
    Fn(next::FnBody),
    Built(Builder<'b, 'a>),
    /// A body built before its lambda, which reads none of its parameters.
    Ready(Box<TExpr>),
}

impl LamBody<'_, '_> {
    fn bare_try(&self) -> Option<Span> {
        match self {
            LamBody::Arm(next::ArmBody::Expr(e)) | LamBody::Fn(next::FnBody::Expr(e)) => {
                e.bare_try()
            }
            _ => None,
        }
    }
    fn is_block(&self) -> bool {
        matches!(
            self,
            LamBody::Arm(next::ArmBody::Block(_) | next::ArmBody::Expr(next::Expr::Block(_)))
                | LamBody::Fn(next::FnBody::Block(_) | next::FnBody::Expr(next::Expr::Block(_)))
        )
    }
    fn falls_through(
        &self,
        todo: cpl_syntax::fall_through::Traps,
    ) -> Option<cpl_syntax::fall_through::End> {
        match self {
            LamBody::Arm(b) => Some(b.falls_through(todo)),
            LamBody::Fn(b) => Some(b.falls_through(todo)),
            LamBody::Built(_) | LamBody::Ready(_) => None,
        }
    }
    fn never_ends(&self, todo: cpl_syntax::fall_through::Traps) -> bool {
        match self {
            LamBody::Arm(next::ArmBody::Expr(e)) => e.never_ends(todo),
            LamBody::Arm(next::ArmBody::Block(b)) => b.never_ends(todo),
            LamBody::Fn(b) => b.never_ends(todo),
            LamBody::Arm(next::ArmBody::Stmt(_)) | LamBody::Built(_) | LamBody::Ready(_) => false,
        }
    }
}

impl<'a> Infer<'a> {
    /// The lambda being made: a nested `fn`'s, made before its block with its group, or a new one.
    fn lambda_id(
        &mut self,
        pre: Option<LambdaId>,
        ptys: &[Ty],
        ret: &Ty,
    ) -> (LambdaId, Vec<LambdaId>) {
        if let Some(id) = pre {
            return (id, self.sticky.lambdas[&id].group.clone());
        }
        let id = self.new_lambda(LambdaInfo {
            params: ptys.to_vec(),
            ret: ret.clone(),
            owner: self.b.decl,
            group: Vec::new(),
            yields: None,
            written: Vec::new(),
            moving: false,
            owned: false,
        });
        (id, Vec::new())
    }
    /// A lambda a `let` puts where its written fn type is wanted promises an owned result
    /// unless that type says `lends` (decision 782).
    pub(super) fn mark_owned(&mut self, v: &TExpr, declared: Option<&Ty>) {
        let (TK::Lambda { id, .. }, Some(Ty::Fn(_, r, _))) = (&v.kind, declared) else {
            return;
        };
        if let (false, Some(l)) = (matches!(**r, Ty::Lends(_)), self.sticky.lambdas.get_mut(id)) {
            l.owned = true;
        }
    }
}

/// The outer body's state a lambda sets aside (`Infer::fence`).
struct Fence {
    ret: super::Ret,
    region: Option<(bool, Ty)>,
    loops: u32,
    loop_frames: Vec<super::labels::Frame>,
    move_floor: Option<VarRef>,
    selves: usize,
}
