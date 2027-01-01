//! A generator of tests passed to a fn that takes a test: `all(x > 1 for x in xs)` is
//! `all(xs, x => x > 1)` (R01.10.1, decision 53).
use super::call::CallArg;
use super::*;
use cpl_base::ids::NodeId;
use cpl_items::decls::Role;

/// `all(x > 1 for x in xs)` as the call it means: what is walked, and the test of each `x`.
pub(super) struct TestsForm {
    pub iter: next::Expr,
    /// `x` and `x > 1` of a one-clause generator; `None` when `iter` is the whole generator, of
    /// several clauses or a filter, whose elements are the tests themselves.
    pub each: Option<(next::Pattern, next::Expr)>,
}

/// `all(x > 1 for x in xs)` passed to a fn whose next parameter is a test is `all(xs, x => x > 1)`:
/// a generator of tests is the predicate (R01.10.1, decision 53).
pub(super) fn tests_form(fd: &decls::FnDecl, args: &[CallArg]) -> Option<TestsForm> {
    let [a] = args else { return None };
    let Some(next::Expr::Generator(g)) = a.written() else {
        return None;
    };
    let test = matches!(fd.params.first().map(|p| &p.ty), Some(Ty::Fn(ps, r, _)) if ps.len() == 1 && **r == Ty::Bool);
    if !(fd.self_mode != SelfMode::None && test) {
        return None;
    }
    let clauses: Vec<next::CompClause> = g.clauses().collect();
    // `all(p[i, j] for i in V, j in V)`, `any(x > 0 for x in xs if odd(x))`: the generator's
    // own elements are the tests, `(..).all(t => t)`.
    let ([c], None) = (
        &clauses[..],
        clauses.iter().find_map(|c| c.filters().next()),
    ) else {
        let iter = next::Expr::Generator(g.clone());
        return Some(TestsForm { iter, each: None });
    };
    Some(TestsForm {
        iter: c.iter()?,
        each: Some((c.pattern()?, g.body()?)),
    })
}

impl Infer<'_> {
    /// Look up the one-argument overload even when the receiver also
    /// provides a no-argument method of this name.
    fn test_member(&self, recv: &Ty, name: Sym) -> Option<decls::Member> {
        self.impls()
            .lookup_member_by(recv, name, |f| decls::takes_call(f, 1, &[]))
    }

    /// A predicate walk only yields the test. Packing every binding into
    /// a key here would copy e.g. a whole row for every column of the row.
    /// Extensions returning hits still need the keyed walk in `tests_args`.
    fn test_source(&mut self, iter: &next::Expr, name: Sym) -> TExpr {
        let (next::Expr::Generator(g), Some(gen)) =
            (iter, self.role_structs.role_struct(Role::Recipe))
        else {
            return self.expr(iter, None);
        };
        // A user trait can be implemented only for lists. Resolve that
        // before checking the body, so each clause is checked once.
        let sets = vec![SetTy::Open; self.items.s(gen).n_sets];
        let stream = Ty::Struct(gen, vec![Ty::Bool], sets);
        if self.test_member(&stream, name).is_none() {
            return self.expr(iter, None);
        }
        let at = self.at(iter);
        let Some(body) = g.body() else {
            return self.unread(at);
        };
        let emit =
            |cx: &mut Self, _: &[VarRef]| TStmt::Yield(cx.expr_to(&body, &Ty::Bool, Why::Elem));
        let mut walk = Vec::new();
        self.open_scope();
        self.comp_clauses(&g.clauses().collect::<Vec<_>>(), None, &emit, at, &mut walk);
        self.close_scope(at);
        self.recipe_body(gen, Ty::Bool, Vec::new(), walk, at)
    }

    /// `count(c == x for c in cs)` where `count` is a `@free_form` member whose next parameter is
    /// a test: `cs.count(c => c == x)`, the member `cs`'s type has, as the plain fn's call reads
    /// it (R01.10.1, decision 323).
    pub(super) fn free_form_tests(
        &mut self,
        n: &str,
        args: &[CallArg],
        (at, id): (Span, NodeId),
        span: Span,
        want: Option<&Ty>,
    ) -> Option<TExpr> {
        let Some(decls::Named::Fn(f)) = self.named(self.b.module, n) else {
            return None;
        };
        let t = tests_form(self.items.f(f), args)?;
        let name = super::member::Called::written(self.syms, n, at, id);
        let seq = self.test_source(&t.iter, name.sym?);
        self.solve();
        let rt = self.recv_ty(&seq.ty);
        let member = self.test_member(&rt, name.sym?);
        // A test over a sequence with no such member is said once, its parameter that error's.
        if member.is_none() && self.top_error(&rt).is_none() {
            let missing = self.no_member(seq.span, &rt, name, None, span);
            let mark = self.mark();
            self.test_lambda(t.each, Some(&missing.ty), span);
            self.drop_made(mark);
            return Some(missing);
        }
        // A test over an error wants that error: its parameter is the error's.
        let test_ty = if let Some(decls::Member::Method(m, ts, ss)) = member {
            let f = self.fnref(m, ts, ss, span);
            let sub = Subst {
                tys: &f.targs,
                sets: &f.sets,
            };
            self.items.f(m).params.first().map(|p| sub.ty(&p.ty))
        } else {
            self.top_error(&rt).is_some().then(|| rt.clone())
        };
        let test = self.test_lambda(t.each, test_ty.as_ref(), span);
        let test = [CallArg::held(None, test, span)];
        Some(self.member_on(seq, name, Some(&test), span, want, &[]))
    }
    /// `all(x > 1 for x in xs)`'s arguments: `xs`, then `x => x > 1`, checked once `xs` has
    /// fixed the type of `x`.
    pub(super) fn tests_args(
        &mut self,
        f: &FnRef,
        fd: &decls::FnDecl,
        t: TestsForm,
        span: Span,
    ) -> Vec<CallArg> {
        let sub = Subst {
            tys: &f.targs,
            sets: &f.sets,
        };
        let iter_at = self.at(&t.iter);
        let mut seq = if self.sequence_receiver(fd) {
            self.fold_source(&t.iter)
        } else {
            self.expr(&t.iter, None)
        };
        if let Some(st) = &fd.self_ty {
            let st = sub.ty(st);
            let st = self.fresh_sets(&st);
            seq = self.coerce(seq, &st, Why::Recv(f.decl));
        }
        self.solve();
        let want = fd.params.first().map(|p| sub.ty(&p.ty));
        let test = self.test_lambda(t.each, want.as_ref(), span);
        vec![
            CallArg::held(None, seq, iter_at),
            CallArg::held(None, test, span),
        ]
    }
}
