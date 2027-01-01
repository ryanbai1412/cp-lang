//! Loops: `for` over a value, an iterator, a walk or a bound, and `yield from` (R06.3).

use super::*;
use cpl_items::decls::Role;
use cpl_syntax::SyntaxToken;

impl<'a> Infer<'a> {
    /// A generator call whose arguments were read into temps first walks after them.
    fn args_first(&self, mut call: TExpr, out: &mut Vec<TStmt>) -> TExpr {
        if let TK::Block(pre, Some(inner)) = &mut call.kind {
            if matches!(&inner.kind, TK::Call { f, .. } if self.items.f(f.decl).region.is_some()) {
                out.append(pre);
                let span = inner.span;
                return *std::mem::replace(inner, Box::new(self.unsaid_node(span)));
            }
        }
        call
    }
    fn iteration_call(&mut self, call: TExpr, rt: &Ty, span: Span) -> TExpr {
        // R02.4.9: an optional tests presence, even when its payload can walk.
        if self.optional_of(rt).is_some() {
            let text = format!(
                "`{}` is an optional, so `for` cannot walk it",
                self.show(rt)
            );
            let msg = Msg::verdict(cpl_diag::codes::TYPE_MISMATCH, text);
            let help = "use `if let` to bind the value when present";
            let cause = self.fail_help(call.span, msg, Some(help.into()));
            return Self::error_said(call.span, cause);
        }
        let iteration = self.rows.role_trait(Role::Iteration);
        let own = (iteration.and_then(|tr| self.rows.own_walk(tr)))
            .filter(|&(n, _)| self.impls().lookup_member(rt, n).is_some());
        let walk = (own.or_else(|| iteration.and_then(|tr| self.rows.walk(tr))))
            .map_or_else(String::new, |(n, _)| self.syms.text(n).to_string());
        let mode = self.region_mode(true);
        self.with_mode(mode, |cx| cx.method_call(call, &walk, vec![], span, false))
    }
    /// `for pats in v`: a value walks by its `recipe`, a bound's walk, or its `each` (else
    /// `iter`); each item is bound by `pats` around `body`.
    pub(super) fn walk_value(
        &mut self,
        mut call: TExpr,
        pats: &[next::Pattern],
        body: impl FnOnce(&mut Self, TExpr, &mut Vec<TStmt>),
        span: Span,
        out: &mut Vec<TStmt>,
    ) {
        call = self.args_first(call, out);
        call = self.walked_as(call);
        if let Some(walk) = self.recipe_walk(&call) {
            let each = |cx: &mut Self, elem: Ty| cx.walk_each(pats, elem, body, span);
            return self.value_walk(walk, call, each, out);
        }
        // `for x in g.out(u)` through a bound on `g`'s type parameter; a bound's value
        // (`s.keys`) walks as the value it returns.
        let yields = |tr: &TraitRef, m: Sym| {
            (self.items.t(tr.tr).methods.get(&m).copied())
                .is_some_and(|m| self.items.f(m).region.is_some())
        };
        call = match call.kind {
            TK::CallTrait {
                tr,
                method,
                recv: Some(recv),
                args,
                ..
            } if yields(&tr, method) => {
                return self.trait_walk((tr, method, recv, args), pats, body, span, out);
            }
            kind => TExpr { kind, ..call },
        };
        if !matches!(&call.kind, TK::Call { f, .. } if self.items.f(f.decl).region.is_some()) {
            // A type without its own `each` walks through its `Seq` impl (R07.1.1).
            let rt = self.shallow(&call.ty);
            if let Ty::Param(p) = rt {
                return self.bound_walk(p, call, pats, body, span, out);
            }
            call = self.iteration_call(call, &rt, span);
        }
        let end = call.span.end;
        let TK::Call { f, recv, args } = call.kind else {
            return self.walked_error(&call.ty, call.span, out);
        };
        let Some((false, elem)) = self.items.f(f.decl).region.clone() else {
            return self.err(
                span,
                Msg::verdict(
                    cpl_diag::codes::TYPE_MISMATCH,
                    "this cannot be walked with `for`",
                ),
            );
        };
        let mut elem = self.result_of(&f, &elem);
        let parts = match pats {
            [next::Pattern::Tuple(t)] => Some((t.patterns().count(), self.at(&pats[0]))),
            [p, _, ..] => Some((pats.len(), self.at(p))),
            _ => None,
        };
        if let Some((n, at)) = parts {
            if let Some(said) = self.destructure_said(f.decl, n, &elem, at, end) {
                elem = Ty::Error(said);
            }
        }
        let (var, body) = self.walk_each(pats, elem, body, span);
        out.push(TStmt::Region {
            callee: Callee::Fn(f),
            recv,
            args,
            var,
            lend: false,
            bound: false,
            body,
        });
    }
    /// `for x in g.out(u)` with `out` a generator of a bound on `g`'s type parameter: the
    /// impl each instance picks runs the body.
    fn trait_walk(
        &mut self,
        (tr, method, recv, args): (TraitRef, Sym, Box<TArg>, Vec<TArg>),
        pats: &[next::Pattern],
        body: impl FnOnce(&mut Self, TExpr, &mut Vec<TStmt>),
        span: Span,
        out: &mut Vec<TStmt>,
    ) {
        let Some(m) = self.items.t(tr.tr).methods.get(&method).copied() else {
            return self.err(
                span,
                Msg::internal("a bound's walk names no fn of its trait"),
            );
        };
        let Some((false, elem)) = self.items.f(m).region.clone() else {
            return self.err(
                span,
                Msg::verdict(
                    cpl_diag::codes::TYPE_MISMATCH,
                    "this cannot be walked with `for`",
                ),
            );
        };
        let (TArg::Value(r) | TArg::Mut(r)) = recv.as_ref();
        let mut tys = vec![r.ty.clone()];
        tys.extend(tr.args.iter().cloned());
        let elem = Subst {
            tys: &tys,
            sets: &[],
        }
        .ty(&elem);
        let (var, body) = self.walk_each(pats, elem, body, span);
        out.push(TStmt::Region {
            callee: Callee::Trait(tr, method),
            recv: Some(recv),
            args,
            var,
            lend: false,
            bound: false,
            body,
        });
    }
    /// `for x in s` with `s` of a type parameter: its bound's `iter` walks it, and each
    /// instance picks the impl (R07.1.1).
    fn bound_walk(
        &mut self,
        p: usize,
        recv: TExpr,
        pats: &[next::Pattern],
        body: impl FnOnce(&mut Self, TExpr, &mut Vec<TStmt>),
        span: Span,
        out: &mut Vec<TStmt>,
    ) {
        let walk = (self.rows.role_trait(Role::Iteration)).and_then(|tr| self.rows.walk(tr));
        let found = (self.bound_traits(p).into_iter())
            .find(|tr| Some(tr.tr) == self.rows.role_trait(Role::Iteration))
            .zip(walk);
        let Some((tr, (walk, m))) = found else {
            let shown = self.show(&recv.ty);
            return self.err(
                span,
                Msg::verdict(
                    cpl_diag::codes::UNKNOWN_FIELD,
                    format!("`{shown}` is not bound by the iteration role's trait (R11.6.1)"),
                ),
            );
        };
        let Some((false, elem)) = self.items.f(m).region.clone() else {
            return self.err(
                span,
                Msg::verdict(
                    cpl_diag::codes::TYPE_MISMATCH,
                    "this cannot be walked with `for`",
                ),
            );
        };
        self.reach(m);
        let mut tys = vec![recv.ty.clone()];
        tys.extend(tr.args.iter().cloned());
        let elem = Subst {
            tys: &tys,
            sets: &[],
        }
        .ty(&elem);
        let (var, body) = self.walk_each(pats, elem, body, span);
        out.push(TStmt::Region {
            callee: Callee::Trait(tr.clone(), walk),
            recv: Some(Box::new(TArg::Value(recv))),
            args: Vec::new(),
            var,
            lend: false,
            bound: false,
            body,
        });
    }
    /// One walk's body over items of type `elem`: a scope binding the item by `pats`, then
    /// `body`. Gives the item's variable and the checked body.
    pub(super) fn walk_each(
        &mut self,
        pats: &[next::Pattern],
        elem: Ty,
        body: impl FnOnce(&mut Self, TExpr, &mut Vec<TStmt>),
        span: Span,
    ) -> (VarRef, TExpr) {
        self.b.env.scopes.push(HashMap::new());
        let (var, open) = self.bind_each(pats, elem.clone(), span);
        let item = TExpr {
            kind: TK::Var(var),
            ty: elem,
            span,
        };
        let b = self.scoped_block(span, |cx, out| {
            out.extend(open);
            body(cx, item, out);
            None
        });
        self.close_scope(span);
        (var, b)
    }
    /// The variable a walk binds each item to, and what opens a destructured one: a name
    /// binds the item, `_` a slot nothing reads, and a tuple or record pattern, or several
    /// patterns (a table's `r, c`), a slot whose parts the body opens with.
    fn bind_each(&mut self, pats: &[next::Pattern], elem: Ty, span: Span) -> (VarRef, Vec<TStmt>) {
        if let [next::Pattern::Path(p)] = pats {
            if let Some(n) = super::pattern::bind_name(p) {
                let var = self.bind_named(&n, elem);
                return (var, Vec::new());
            }
        }
        if let [] | [next::Pattern::Wildcard(_)] = pats {
            return (self.temp("$each", elem), Vec::new());
        }
        let var = self.temp("$item", elem.clone());
        let item = TExpr {
            kind: TK::Var(var),
            ty: elem.clone(),
            span,
        };
        let mut open = Vec::new();
        match pats {
            [p] => self.let_pattern(p, false, item, &mut open),
            ps => {
                let tys = self.field_tys(&elem).map(|(_, t)| t).unwrap_or_default();
                let fault = (tys.len() != ps.len()).then(|| {
                    let clash = self.clash_in(&elem);
                    let (k, n, t) = (ps.len(), tys.len(), self.show(&elem));
                    let what = format!("these {k} patterns name the parts of `{t}`, which has {n}");
                    self.report(
                        span,
                        Msg::verdict(cpl_diag::codes::TYPE_MISMATCH, what),
                        clash,
                    )
                });
                for (k, p) in ps.iter().enumerate() {
                    let ty = tys.get(k).cloned().unwrap_or_else(|| {
                        Ty::Error(fault.clone().unwrap_or_else(|| self.unsaid(span)))
                    });
                    let kind = TK::Field(Box::new(item.clone()), k);
                    self.let_pattern(p, false, TExpr { kind, ty, span }, &mut open);
                }
            }
        }
        (var, open)
    }
    /// An error walked is that error's node: what the walk fills is too (`comp_of`).
    fn walked_error(&mut self, ty: &Ty, span: Span, out: &mut Vec<TStmt>) {
        if let Some(cause) = self.top_error(ty) {
            out.push(TStmt::Expr(Self::error_said(span, cause)));
        }
    }
    /// `for pats in iter: body` over a value already checked (a table's `r, c`, a
    /// comprehension's clause).
    pub(super) fn for_over(
        &mut self,
        pats: &[next::Pattern],
        iter: TExpr,
        body: impl FnOnce(&mut Self, &mut Vec<TStmt>),
        at: Span,
        out: &mut Vec<TStmt>,
    ) {
        self.walk_value(iter, pats, |cx, _, out| body(cx, out), at, out)
    }
    /// `for a in xs if p, b in ys: body` runs as the nested `for`s and `if`s it folds to, so
    /// `break` and `continue` are the innermost clause's (R06.4).
    pub(super) fn for_clauses(
        &mut self,
        clauses: &[next::ForClause],
        body: &next::Block,
        at: Span,
        out: &mut Vec<TStmt>,
    ) {
        let Some((c, rest)) = clauses.split_first() else {
            return self.block_into(body, out);
        };
        let (Some(pat), Some(iter)) = (c.pattern(), c.iter()) else {
            return;
        };
        let conds: Vec<next::Condition> = c.filters().collect();
        self.b.env.loops += 1;
        let walk =
            |cx: &mut Self, out: &mut Vec<TStmt>| cx.for_filters(&conds, body, rest, at, out);
        self.for_loop(&pat, &iter, walk, at, out);
        self.b.env.loops -= 1;
    }
    fn for_filters(
        &mut self,
        conds: &[next::Condition],
        body: &next::Block,
        rest: &[next::ForClause],
        at: Span,
        out: &mut Vec<TStmt>,
    ) {
        match conds.split_first() {
            None if rest.is_empty() => self.block_into(body, out),
            None => {
                let before = self.frame_hits();
                self.for_clauses(rest, body, at, out);
                self.leave_broken(&before, at, out);
            }
            Some((c, more)) => {
                let then =
                    |cx: &mut Self, out: &mut Vec<TStmt>| cx.for_filters(more, body, rest, at, out);
                self.if_then(c, then, at, out)
            }
        }
    }
    /// `for pat in iter: body`: a declared domain's ordinals, a closed range of `Int`s, or a
    /// value walked through its `Seq` (R06.3).
    pub(super) fn for_loop(
        &mut self,
        pat: &next::Pattern,
        iter: &next::Expr,
        mut body: impl FnMut(&mut Self, &mut Vec<TStmt>),
        at: Span,
        out: &mut Vec<TStmt>,
    ) {
        let iter_at = self.at(iter);
        let it = super::index::unparen(iter.clone());
        if let Some(values) = self.reflected(&it) {
            return self.fields_walk(pat, &values, body, at, out);
        }
        // A bare `..` names no domain to walk (R04.4.11).
        if let next::Expr::Range(r) = &it {
            if r.lo().is_none() && r.hi().is_none() && r.step().is_none() {
                let text = cpl_diag::msgs::check::BARE_MEANS_ALL_DIMENSION.say(&[]);
                let help = "name what to walk: `for x in D` or `for i in 0..n`".to_string();
                let msg = Msg::verdict(cpl_diag::codes::EXPECTED_EXPR, text);
                return self.err_help(iter_at, msg, Some(help));
            }
        }
        // A name, or `_`: an item nothing reads.
        let bound: Option<Option<SyntaxToken>> = match pat {
            next::Pattern::Path(p) => super::pattern::bind_name(p).map(Some),
            next::Pattern::Wildcard(_) => Some(None),
            _ => None,
        };
        let Some(name) = bound else {
            return self.walk_iter(pat, &it, body, at, out);
        };
        let counter = |cx: &mut Self, ty: Ty| match &name {
            Some(n) => cx.bind_named(n, ty),
            None => cx.temp("$each", ty),
        };
        // A declared domain's positions are its ordinals; any other walks its `Seq`.
        if let next::Expr::Name(dn) = &it {
            let ordinals = (dn.ident())
                .and_then(|t| self.domain_named_at(&t))
                .filter(|d| matches!(d, Ty::Dom(_)));
            if let Some(dty) = ordinals {
                let lo = TExpr {
                    kind: TK::Int(0),
                    ty: Ty::Int,
                    span: at,
                };
                let hi = TExpr {
                    kind: TK::DomLen(dty.clone()),
                    ty: Ty::Int,
                    span: at,
                };
                self.b.env.scopes.push(HashMap::new());
                let var = counter(self, dty);
                let b = self.scoped_block(at, |cx, out| {
                    body(cx, out);
                    None
                });
                self.close_scope(at);
                return out.push(TStmt::For(var, lo, hi, Box::new(b), false));
            }
        }
        let next::Expr::Range(r) = &it else {
            return self.walk_iter(pat, &it, body, at, out);
        };
        let (Some(lo), Some(hi), None) = (r.lo(), r.hi(), r.step()) else {
            return self.walk_iter(pat, &it, body, at, out);
        };
        let inclusive = r.is_inclusive();
        let first = self.expr(&lo, Some(&Ty::Int));
        let first = self.read_end(first, &Why::Counted);
        // A domain's or an endpoint's range walks its `Seq`; only `Int` ends count here.
        if self.ord_ends(&first.ty, None).is_some() || self.endpoint_struct(&first.ty).is_some() {
            let r = self.range_from(first, &hi, inclusive, None, None, iter_at);
            return self.walk_value(
                r,
                std::slice::from_ref(pat),
                |cx, _, out| body(cx, out),
                at,
                out,
            );
        }
        let lo = self.coerce(first, &Ty::Int, Why::Counted);
        let hi = self.expr_to(&hi, &Ty::Int, Why::Start(lo.span));
        self.b.env.scopes.push(HashMap::new());
        let var = counter(self, Ty::Int);
        let b = self.scoped_block(at, |cx, out| {
            body(cx, out);
            None
        });
        self.close_scope(at);
        out.push(TStmt::For(var, lo, hi, Box::new(b), inclusive));
    }
    /// `for pat in xs` through the type's own walk: `gen(args)`, `xs.getter`, or `xs`'s `Seq`.
    fn walk_iter(
        &mut self,
        pat: &next::Pattern,
        iter: &next::Expr,
        body: impl FnOnce(&mut Self, &mut Vec<TStmt>),
        at: Span,
        out: &mut Vec<TStmt>,
    ) {
        let mode = self.region_mode(matches!(iter, next::Expr::Call(_) | next::Expr::Field(_)));
        let call = self.with_mode(mode, |cx| cx.expr(iter, None));
        self.walk_value(
            call,
            std::slice::from_ref(pat),
            |cx, _, out| body(cx, out),
            at,
            out,
        )
    }
    /// `yield from xs` is `for x in xs: yield x`, over any `Seq` (R06.3.6).
    pub(super) fn yield_all(&mut self, seq: &next::Expr, span: Span, out: &mut Vec<TStmt>) {
        let Some((false, t)) = self.b.env.region.clone() else {
            let code = cpl_diag::codes::TYPE_MISMATCH;
            return self.err(
                span,
                Msg::verdict(code, "`yield` outside a fn that `yields`"),
            );
        };
        let it = super::index::unparen(seq.clone());
        let mode = self.region_mode(matches!(it, next::Expr::Call(_) | next::Expr::Field(_)));
        let call = self.with_mode(mode, |cx| cx.expr(&it, None));
        self.b.env.loops += 1;
        let why = Why::Yields(self.b.decl);
        let each = move |cx: &mut Self, item: TExpr, out: &mut Vec<TStmt>| {
            let v = cx.coerce(item, &t, why);
            out.push(TStmt::Yield(v))
        };
        self.walk_value(call, &[], each, span, out);
        self.b.env.loops -= 1;
    }
}

impl Infer<'_> {
    pub(super) fn while_stmt(&mut self, w: &next::WhileStmt, out: &mut Vec<TStmt>) {
        let (Some(c), Some(body)) = (w.cond(), w.body()) else {
            return;
        };
        let c = self.cond(&c);
        self.b.env.loops += 1;
        let b = self.block(&body, Some(Want::UNIT));
        self.b.env.loops -= 1;
        self.close_scope(Span::new(c.span.start, b.span.end));
        out.push(TStmt::While(c, b));
    }
}
