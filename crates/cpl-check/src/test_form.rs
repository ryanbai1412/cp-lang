//! A generator of tests passed to a fn that takes a test: `all(x > 1 for x in xs)` is
//! `all(xs, x => x > 1)` (R01.10.1, decision 53).
use super::call::CallArg;
use super::*;
use cpl_base::ids::NodeId;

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
        let seq = self.expr(&t.iter, None);
        self.solve();
        let rt = self.recv_ty(&seq.ty);
        // Infer the predicate from the same one-argument overload the call
        // will use, even when the receiver also has a zero-argument method.
        let member = name.sym.and_then(|n| {
            self.impls()
                .lookup_member_by(&rt, n, |f| decls::takes_call(f, 1, &[]))
        });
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
        let mut seq = self.expr(&t.iter, None);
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
