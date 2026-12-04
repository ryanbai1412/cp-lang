//! `Str of "01"` (R02.3.2): a string whose characters come from an alphabet, held to it where
//! a value is stored or read as one.
use super::*;
use cpl_items::decls::Role;

/// `Str of "01"`: the type it refines, its alphabet, and the alphabet as written.
pub(super) struct Spelled {
    pub base: next::Type,
    alphabet: String,
    written: String,
}

/// `t`'s parts when it is `Str of ".."`.
fn spelled(t: &next::Type) -> Option<Spelled> {
    let next::Type::Alphabet(a) = t else {
        return None;
    };
    let tok = a.alphabet()?;
    Some(Spelled {
        base: a.base()?,
        alphabet: literal_text(tok.text())?,
        written: tok.text().to_string(),
    })
}

/// A string literal's characters, escapes read; `None` when it has holes.
fn literal_text(text: &str) -> Option<String> {
    use cpl_syntax::literal::{string_parts, unescape, StrPart};
    let parts = string_parts(text);
    let each = |p: &StrPart| match p {
        StrPart::Text(s) => Some(unescape(&text[s.start as usize..s.end as usize])),
        StrPart::Expr(_) => None,
    };
    parts.iter().map(each).collect()
}

impl Infer<'_> {
    /// The type `t` writes, and its alphabet when it is `Str of ".."`, which refines its base.
    pub(super) fn spelled_ty(
        &mut self,
        t: &next::Type,
        out: &mut Vec<TStmt>,
    ) -> (Ty, Option<Spelled>) {
        let s = spelled(t);
        (self.body_ty(s.as_ref().map_or(t, |s| &s.base), out), s)
    }
    /// `read<Str of "01">()`: `n`'s written type arguments, with a lone `Str of ".."` one read
    /// as its base when `n` gives a value of it, and the alphabet that value is then held to.
    pub(super) fn unspelled(
        &self,
        n: &str,
        mut targs: Vec<next::Type>,
    ) -> (Vec<next::Type>, Option<Spelled>) {
        let gives =
            |f| (self.items.f(f).generics.len(), &self.items.f(f).ret) == (1, &Ty::Param(0));
        let f = self.fn_named(self.b.module, n).filter(|&f| gives(f));
        let mut s = None;
        if let ([t], Some(_)) = (&mut targs[..], f) {
            s = spelled(t).inspect(|s| *t = s.base.clone());
        }
        (targs, s)
    }
    /// `read<Str of "01">()`'s value `v`, its characters checked as a read's.
    pub(super) fn spelled_read(&mut self, v: TExpr, s: Option<&Spelled>) -> TExpr {
        match s {
            Some(s) => self.spelled_as(v, s, None, CheckKind::ReadRange),
            None => v,
        }
    }
    /// `let x: Str of "01" = init`'s value `v`: checked as a read's when `init` reads it.
    pub(super) fn spelled_let(
        &mut self,
        v: TExpr,
        s: Option<&Spelled>,
        init: &next::Expr,
    ) -> TExpr {
        let Some(s) = s else {
            return v;
        };
        let kind = [CheckKind::RangeStore, CheckKind::ReadRange][self.is_input(&v) as usize];
        self.spelled_as(v, s, Some(init), kind)
    }
    /// `v` held to `s`'s alphabet: a literal (`init`) with a character outside it is E0902; any
    /// other value is checked as it runs, trapping as `kind`.
    fn spelled_as(
        &mut self,
        v: TExpr,
        s: &Spelled,
        init: Option<&next::Expr>,
        kind: CheckKind,
    ) -> TExpr {
        let span = v.span;
        let literal = (init.cloned()).and_then(|e| next::Literal::cast(e.syntax().clone()));
        let literal =
            (literal.and_then(|l| l.token())).filter(|t| t.kind() == cpl_syntax::TokenKind::Str);
        if let Some(text) = literal.and_then(|t| literal_text(t.text())) {
            if let Some(c) = text.chars().find(|c| !s.alphabet.contains(*c)) {
                let msg = format!("{c:?} is never a character of `Str of {}`", s.written);
                self.err(span, Msg::verdict(cpl_diag::codes::RANGE_STORE_CONST, msg));
            }
            return v;
        }
        let mk = |kind, ty| TExpr { kind, ty, span };
        self.b.scopes.push(Default::default());
        let tmp = self.temp("$spelled", v.ty.clone());
        let var = mk(TK::Var(tmp), v.ty.clone());
        let raw = mk(TK::Text(s.alphabet.clone()), Ty::Raw(Box::new(Ty::Char)));
        let n = mk(TK::Int(s.alphabet.len() as i64), Ty::Int);
        let ok = self.marked_call(
            self.rows.role_fn(Role::Alphabet),
            "alphabet",
            vec![var.clone(), raw, n],
            span,
        );
        let msg = "a character outside its alphabet".to_string();
        let stmts = vec![TStmt::Let(tmp, v), TStmt::Assert(ok, msg, span, kind)];
        self.b.scopes.pop();
        let ty = var.ty.clone();
        mk(TK::Block(stmts, Some(Box::new(var))), ty)
    }
}
