//! `Str of "01"` and `Str(len: 1..=n)` (R02.3.2): a string whose characters come from an
//! alphabet, or whose length is in a range, held to it where a value is stored or read as one.
use super::call::{ArgValue, CallArg};
use super::*;
use cpl_items::decls::Role;
use cpl_syntax::SyntaxToken;
use std::collections::BTreeMap;

/// `Str of "01"` or `Str(len: 1..=n)`: the type it refines, its alphabet (read, then as written)
/// and its length's range.
#[derive(Clone)]
pub(super) struct Spelled {
    pub base: next::Type,
    alphabet: Option<(String, String)>,
    len: Option<next::RangeExpr>,
}

/// What a local's declaration proves of it or holds it to.
#[derive(Default)]
pub(super) struct Held {
    /// The half-open interval of source keys proven for an immutable binding
    /// (R07.4.5).
    pub view_keys: BTreeMap<VarRef, (i128, i128)>,
    /// The `Str of ".."` or `Str(len: ..)` a local of a body was declared as, which a later store
    /// is held to.
    pub spelled: BTreeMap<(Option<FnId>, VarRef), Spelled>,
}

/// `1..=n` of `Str(len: 1..=n)` (R02.3.2), a type's one labelled refinement.
fn len_of(t: &next::Type) -> Option<next::RangeExpr> {
    let next::Type::Path(p) = t else {
        return None;
    };
    let len = |a: &next::Arg| a.label().is_some();
    let next::Expr::Range(r) = p.args()?.args().find(len)?.value()? else {
        return None;
    };
    Some(r)
}

/// `len` of `Str(len: 1..=n)`, the label of a type's one labelled refinement.
fn len_label(t: &next::Type) -> Option<SyntaxToken> {
    let next::Type::Path(p) = t else {
        return None;
    };
    p.args()?.args().find_map(|a| a.label())
}

/// `t`'s parts when it is `Str of ".."`, `Str(len: ..)` or both.
fn spelled(t: &next::Type) -> Option<Spelled> {
    let next::Type::Alphabet(a) = t else {
        let len = len_of(t)?;
        return Some(Spelled {
            base: t.clone(),
            alphabet: None,
            len: Some(len),
        });
    };
    let (tok, base) = (a.alphabet()?, a.base()?);
    Some(Spelled {
        len: len_of(&base),
        base,
        alphabet: Some((literal_text(tok.text())?, tok.text().to_string())),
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
        drawn: bool,
    ) -> (Ty, Option<Spelled>) {
        let s = spelled(t);
        let ty = self.body_ty_in(s.as_ref().map_or(t, |s| &s.base), &[], out, false, drawn);
        if let Some(label) = s.as_ref().and_then(|s| len_label(&s.base)) {
            self.resolve_label(&ty, &label);
        }
        (ty, s)
    }
    /// `gen<Str of "ab">(len: ..)`'s arguments: its alphabet passed as `of:` unless written, so
    /// the draw gives only its characters (R06.4.3).
    pub(super) fn drawn(
        &mut self,
        t: &next::Type,
        args: &[CallArg],
        out: &mut Vec<TStmt>,
        span: Span,
    ) -> (Ty, Option<Spelled>, Vec<CallArg>) {
        let (ty, s) = self.spelled_ty(t, out, true);
        let args = self.drawn_args(s.as_ref(), args, span);
        (ty, s, args)
    }
    fn drawn_args(&mut self, s: Option<&Spelled>, args: &[CallArg], span: Span) -> Vec<CallArg> {
        let mut out = args.to_vec();
        let written = args.iter().any(|a| a.label.as_deref() == Some("of"));
        if let (Some((alphabet, _)), false) = (s.and_then(|s| s.alphabet.as_ref()), written) {
            let value = self.text_value(alphabet.clone(), span);
            out.push(CallArg {
                label: Some("of".into()),
                value: ArgValue::Checked(Box::new(value)),
                mutable: false,
                at: span,
                label_at: None,
                label_id: None,
                id: None,
            });
        }
        out
    }
    /// `len` of `Str(len: 1..=n)` names the base's `@get` member `len` (R02.3.2).
    fn resolve_label(&mut self, base: &Ty, label: &SyntaxToken) {
        let n = self.syms.get(label.text());
        let to = n.and_then(|n| self.probe(|c| c.member_answer(base, n)));
        if let Some(to) = to {
            self.resolve(Self::tok(label), to);
        }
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
    /// The `Str of ".."` or `Str(len: ..)` local `var` was declared as; a body names a top-level
    /// `var` by its key, held to the type the top level wrote.
    fn var_spelled(&self, var: VarRef) -> Option<Spelled> {
        if let Some(s) = self.b.env.held.spelled.get(&(self.b.decl, var)) {
            return Some(s.clone());
        }
        let VarRef::Named(cpl_ty::ty::Named::Top(k)) = var else {
            return None;
        };
        if let Some((_, s)) = self.tops.named.get(&k) {
            return self.written_spelled(s.as_ref()?);
        }
        self.written_spelled(self.tops.top_keys.iter().find(|t| t.2 == k)?.3.as_ref()?)
    }
    /// The `Str of ".."` or `Str(len: ..)` written at `at`.
    fn written_spelled(&self, at: &cpl_base::ids::NodeRef) -> Option<Spelled> {
        spelled(&self.bodies.node(at).and_then(next::Type::cast)?)
    }
    /// The written `Str of ".."` or `Str(len: ..)` of field `i` of struct type `t`.
    fn field_spelled(&mut self, t: &Ty, i: usize) -> Option<Spelled> {
        let Ty::Struct(d, ..) = self.shallow(t) else {
            return None;
        };
        self.written_spelled(self.items.s(d).spelled.get(i)?.as_ref()?)
    }
    /// `x = v` (or `x += v`) of a local or field `place` declared `Str of ".."` or `Str(len: ..)`: `v`
    /// held to it, as its initializer was; `value` is what `=` stores, for a literal's check.
    pub(super) fn spelled_store(
        &mut self,
        place: &TExpr,
        v: TExpr,
        value: Option<&next::Expr>,
    ) -> TExpr {
        let s = if let TK::Var(var) = &place.kind {
            self.var_spelled(*var)
        } else if let TK::Field(b, i) = &place.kind {
            self.field_spelled(&b.ty, *i)
        } else {
            None
        };
        let Some(s) = s else {
            return v;
        };
        let kind = [CheckKind::RangeStore, CheckKind::ReadRange][self.is_input(&v) as usize];
        self.spelled_as(v, &s, value, kind)
    }
    /// `f(a)` for a parameter written `w`, `Str of ".."` or `Str(len: ..)`: the checks of `v`, the
    /// argument bound to the parameter's name, which read it without moving it.
    pub(super) fn spelled_arg(&mut self, w: &next::Type, v: &TExpr) -> Option<Vec<TStmt>> {
        let s = spelled(w)?;
        self.b.env.scopes.push(Default::default());
        let checks = self.spelled_checks(v, &s, CheckKind::RangeStore);
        self.b.env.scopes.pop();
        Some(checks)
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
            if let Some((alphabet, written)) = &s.alphabet {
                if let Some(c) = text.chars().find(|c| !alphabet.contains(*c)) {
                    let msg = format!("{c:?} is never a character of `Str of {written}`");
                    self.err(span, Msg::verdict(cpl_diag::codes::RANGE_STORE_CONST, msg));
                }
            }
            if s.len.is_none() {
                return v;
            }
        }
        self.b.env.scopes.push(Default::default());
        let tmp = self.temp("$spelled", v.ty.clone());
        let var = TExpr {
            kind: TK::Var(tmp),
            ..v.clone()
        };
        let mut stmts = vec![TStmt::Let(tmp, v)];
        stmts.extend(self.spelled_checks(&var, s, kind));
        self.b.env.scopes.pop();
        let (ty, span) = (var.ty.clone(), var.span);
        TExpr {
            kind: TK::Block(stmts, Some(Box::new(var))),
            ty,
            span,
        }
    }
    /// The checks that the string `var` names is held to `s`, each trapping as `kind`.
    fn spelled_checks(&mut self, var: &TExpr, s: &Spelled, kind: CheckKind) -> Vec<TStmt> {
        let span = var.span;
        let mk = |kind, ty| TExpr { kind, ty, span };
        let len = self.temp("$spelled_len", Ty::Int);
        let got = mk(TK::Var(len), Ty::Int);
        let (alphabet, n) = (s.alphabet.as_ref()).map_or((String::new(), -1), |(a, _)| {
            (a.clone(), a.chars().count() as i64)
        });
        let raw = mk(TK::Text(alphabet), Ty::Raw(Box::new(Ty::Char)));
        let n = mk(TK::Int(n), Ty::Int);
        let call = self.marked_call(
            self.rows.role_fn(Role::Alphabet),
            "alphabet",
            vec![var.clone(), raw, n],
            span,
        );
        let mut stmts = vec![TStmt::Let(len, call)];
        let mut holds = |op, end: TExpr, msg: &str| {
            let c = mk(TK::Cmp(op, Box::new(got.clone()), Box::new(end)), Ty::Bool);
            stmts.push(TStmt::Assert(c, msg.to_string(), span, kind, None));
        };
        if s.alphabet.is_some() {
            holds(
                CmpOp::Ge,
                mk(TK::Int(0), Ty::Int),
                "a character outside its alphabet",
            );
        }
        if let Some(r) = &s.len {
            let hi = [CmpOp::Lt, CmpOp::Le][r.is_inclusive() as usize];
            let ends = [(r.lo(), CmpOp::Ge), (r.hi(), hi)];
            let ends: Vec<_> = (ends.into_iter())
                .filter_map(|(e, op)| Some((self.expr(&e?, Some(&Ty::Int)), op)))
                .collect();
            for (end, op) in ends {
                holds(op, end, "a length outside its range");
            }
        }
        stmts
    }
}
