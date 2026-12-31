//! An `assert`'s message: its text when it has no holes, else the call that builds it when
//! the assert fails (R09.3.7).

use super::*;

/// The text of an `assert`'s message, a string literal's text parts.
pub(super) fn assert_text(m: &next::Expr) -> Option<String> {
    let next::Expr::Literal(l) = m else {
        return None;
    };
    let tok = l.token()?;
    if !matches!(tok.kind(), cpl_syntax::TokenKind::Str) {
        return None;
    }
    let text = tok.text();
    let parts = cpl_syntax::literal::string_parts(text);
    let text_of = |p: &cpl_syntax::literal::StrPart| match p {
        cpl_syntax::literal::StrPart::Text(s) => {
            cpl_syntax::literal::unescape(&text[s.start as usize..s.end as usize])
        }
        cpl_syntax::literal::StrPart::Expr(_) => String::new(),
    };
    Some(parts.iter().map(text_of).collect())
}

/// What a failed key test `assert i in s.keys` says: the key and the keys it is outside.
pub(super) fn key_test_text(c: &next::Expr) -> Option<String> {
    use cpl_syntax::ast::AstNode;
    let next::Expr::Compare(c) = c else {
        return None;
    };
    let [k, s] = <[next::Expr; 2]>::try_from(c.operands().collect::<Vec<_>>()).ok()?;
    let (k, s) = (k.syntax().text(), s.syntax().text());
    Some(format!("key `{k}` outside `{s}`"))
}

impl Infer<'_> {
    /// Whether `c`, an `assert`'s whole condition, is a key test `i in s.keys`: the `in`
    /// operator on the `keys` of `s`'s `@role(indexed)` impl, a `bounds` check (R09.3.10).
    pub(super) fn is_key_test(&self, c: &TExpr) -> bool {
        let role = |m| self.rows.role_member(m).map(|(name, _)| name);
        let (Some(keys), Some(indexed)) = (
            role(cpl_syntax::grammar::RoleMember::Keys),
            self.rows.role_trait(decls::Role::Indexed),
        ) else {
            return false;
        };
        let Some(((tr, name), s)) = self.trait_fn_call(c) else {
            return false;
        };
        let is_in = self
            .rows
            .operator_of(tr)
            .is_some_and(|op| self.syms.get("in") == Some(op));
        is_in
            && (self.rows.operator_method(tr)).is_some_and(|(m, _)| m == name)
            && self
                .trait_fn_call(s)
                .is_some_and(|(of, _)| of == (indexed, keys))
    }
    /// The trait fn `e` calls, as its trait and name, and its receiver: a call of a bound's fn,
    /// of the trait's own fn, or of an impl's.
    fn trait_fn_call<'e>(&self, e: &'e TExpr) -> Option<((TraitId, Sym), &'e TExpr)> {
        let arg = |r: &'e TArg| match r {
            TArg::Value(r) | TArg::Mut(r) => r,
        };
        if let TK::CallTrait {
            tr,
            method,
            recv: Some(r),
            ..
        } = &e.kind
        {
            return Some(((tr.tr, *method), arg(r)));
        }
        let TK::Call {
            f, recv: Some(r), ..
        } = &e.kind
        else {
            return None;
        };
        let d = self.items.f(f.decl);
        let tr = match d.owner? {
            decls::Owner::Impl(i) => self.items.imp(i).trait_.tr,
            decls::Owner::Trait(tr) => tr,
            decls::Owner::Struct(_) => return None,
        };
        Some(((tr, Sym::of(&d.name)), arg(r)))
    }
    /// `assert c` or `assert c, m`: a key test is a `bounds` check, any other an assert (R09.3).
    pub(super) fn assert_stmt(&mut self, a: &next::AssertStmt, span: Span, out: &mut Vec<TStmt>) {
        let Some(written) = a.cond() else {
            return;
        };
        let c = self.bool_cond(&written);
        let text = a.message().map(|m| (assert_text(&m), m));
        let built = match &text {
            Some((None, m)) => self.failed_with(m, span).map(Box::new),
            Some((Some(_), _)) | None => None,
        };
        let key_test = self.is_key_test(&c);
        let kind = if key_test {
            CheckKind::Key
        } else {
            CheckKind::Assert
        };
        let said = text.and_then(|(t, _)| t);
        let said = said.or_else(|| key_test.then(|| key_test_text(&written))?);
        let msg = said.unwrap_or_else(|| "assertion failed".into());
        out.push(TStmt::Assert(c, msg, span, kind, built));
    }
    /// The call that traps with message `m` when an `assert` fails: `m` has holes, so it is
    /// built only then, through the `@role(fail)` fn (R09.3.7).
    pub(super) fn failed_with(&mut self, m: &next::Expr, span: Span) -> Option<TExpr> {
        let v = self.expr(m, None);
        let fail = self.rows.role_fn(Role::Fail)?;
        let f = self.fnref(fail, Vec::new(), Vec::new(), span);
        let formals = self.formals(
            &Subst {
                tys: &f.targs,
                sets: &f.sets,
            },
            fail,
            self.items.f(fail),
        );
        let want = formals.first()?.ty.clone();
        self.oblige(&f, span);
        let v = self.coerce(v, &want, Why::Checked);
        let call = TK::Call {
            f,
            recv: None,
            args: vec![TArg::Value(v)],
        };
        Some(TExpr {
            kind: call,
            ty: Ty::Unit,
            span,
        })
    }
}
