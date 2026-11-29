//! Reflection: `for f in fields(x)` walks a value's fields, and `P(e for f in fields(..))`
//! builds one field by field, each unrolled into ordinary code (decisions 28.1, 28.6, 28.9).

use super::call::{ArgValue, CallArg};
use super::*;
use cpl_diag::msgs::check as m;

impl Cx<'_> {
    /// `fields(a, b)`'s values when `iter` is the walk: a call, with plain arguments, of the
    /// `@role(fields)` fn, found in [`Cx::name`]'s order, so a program's own `fields` wins.
    pub(super) fn reflected(&self, iter: &next::Expr) -> Option<Vec<next::Expr>> {
        let next::Expr::Call(c) = super::index::unparen(iter.clone()) else {
            return None;
        };
        let next::Expr::Name(n) = c.callee()? else {
            return None;
        };
        let name = n.ident()?;
        let walks = !self.hidden(name.text())
            && (self.fn_named(self.b.module, name.text()))
                .is_some_and(|f| self.rows.role_fn(Role::Fields) == Some(f));
        let args: Vec<next::Arg> = c.args()?.args().collect();
        let plain = !args.is_empty() && args.iter().all(|a| a.label().is_none());
        (walks && plain).then(|| args.iter().filter_map(|a| a.value()).collect())
    }
    fn said(&mut self, span: Span, msg: &cpl_diag::msgs::Msg, args: &[&dyn std::fmt::Display]) {
        self.err(span, Msg::verdict(msg.code(), msg.say(args)));
    }
    /// The values walked, each checked and held in a temporary, with its type.
    fn hold_values(&mut self, values: &[next::Expr], out: &mut Vec<TStmt>) -> Vec<(TExpr, Ty)> {
        let mut held = Vec::new();
        for v in values {
            let at = self.at(v);
            let e = self.expr(v, None);
            let t = self.zonk(&e.ty);
            let var = self.temp("$fields", t.clone());
            out.push(TStmt::Let(var, e));
            let kind = TK::Var(var);
            held.push((
                TExpr {
                    kind,
                    ty: t.clone(),
                    span: at,
                },
                t,
            ));
        }
        held
    }
    /// The field types of each value walked together, or `None` once one has been reported.
    fn shapes(&mut self, held: &[(TExpr, Ty)]) -> Option<Vec<Vec<Ty>>> {
        let mut shapes: Vec<Vec<Ty>> = Vec::new();
        for (e, t) in held {
            if self.mentions_error(t) {
                return None;
            }
            if matches!(self.shallow(t), Ty::Param(_)) {
                let kind = "`fields` of a type parameter's value".to_string();
                self.err(e.span, Unbuilt::Expression { kind });
                return None;
            }
            let Some((_, tys)) = self.field_tys(t) else {
                let shown = self.show(t);
                let text = m::TYPE_MISMATCH_FIELDS_WALKS_THE_FIELDS.say(&[&shown]);
                let mut msg = Msg::verdict(m::TYPE_MISMATCH_FIELDS_WALKS_THE_FIELDS.code(), text);
                msg.help = Some("pass a struct or tuple value: `for f in fields(p):`".to_string());
                self.err(e.span, msg);
                return None;
            };
            if shapes.first().is_some_and(|f| f.len() != tys.len()) {
                let shown = self.show(t);
                self.said(
                    e.span,
                    &m::TYPE_MISMATCH_FIELDS_WALKS_VALUES_WITH,
                    &[&shown, &tys.len()],
                );
                return None;
            }
            shapes.push(tys);
        }
        Some(shapes)
    }
    /// What the walk binds at field `i`: that field of the one value, or the tuple of each
    /// value's.
    fn at_field(&mut self, parts: Vec<TExpr>, span: Span) -> TExpr {
        match <[TExpr; 1]>::try_from(parts) {
            Ok([one]) => one,
            Err(parts) => {
                let Some(d) = self.shapes.tuple(parts.len()) else {
                    let kind = "Tuple".to_string();
                    self.err(span, Unbuilt::Expression { kind });
                    return Self::error_node(span);
                };
                let ty = Ty::Struct(d, parts.iter().map(|p| p.ty.clone()).collect(), Vec::new());
                TExpr {
                    kind: TK::Struct(parts),
                    ty,
                    span,
                }
            }
        }
    }
    /// `for pat in fields(a, b): body`, unrolled: `body` once per field in declaration order,
    /// with `pat` bound to that field (decision 28.1); over an enum, once per field of the
    /// variant each value is, run when all are that variant (decision 28.6).
    pub(super) fn fields_walk(
        &mut self,
        pat: &next::Pattern,
        values: &[next::Expr],
        mut body: impl FnMut(&mut Self, &mut Vec<TStmt>),
        at: Span,
        out: &mut Vec<TStmt>,
    ) {
        let held = self.hold_values(values, out);
        let said = self.errors.len();
        let outer = self.b.fields_at.replace(self.b.loops);
        let mut each = |cx: &mut Self, v: TExpr, out: &mut Vec<TStmt>| {
            let b = cx.scoped_block(at, |cx, out| {
                cx.let_pattern(pat, false, v, out);
                body(cx, out);
                None
            });
            out.push(TStmt::Expr(b));
        };
        let first = self.shallow(&held[0].1);
        let variants = match &first {
            Ty::Struct(e, targs, _) if !self.items.s(*e).variants.is_empty() => {
                Some((*e, targs.clone()))
            }
            _ => None,
        };
        if let Some((e, targs)) = variants {
            if let Some((v, t)) = held.iter().find(|(_, t)| self.zonk(t) != self.zonk(&first)) {
                let (this, first) = (self.show(t), self.show(&first));
                self.said(
                    v.span,
                    &m::TYPE_MISMATCH_FIELDS_WALKS_VALUES_OF,
                    &[&this, &first],
                );
            } else {
                for i in 0..self.items.s(e).variants.len() {
                    let (p, tys) = self.variant_tys(e, &targs, i);
                    let mut stmts = Vec::new();
                    for (k, fty) in tys.iter().enumerate() {
                        let parts = (held.iter())
                            .map(|(v, _)| {
                                let kind = TK::Payload(Box::new(v.clone()), i);
                                let ty = Ty::Struct(p, targs.clone(), Vec::new());
                                let pay = TExpr {
                                    kind,
                                    ty,
                                    span: v.span,
                                };
                                let kind = TK::Field(Box::new(pay), k);
                                TExpr {
                                    kind,
                                    ty: fty.clone(),
                                    span: v.span,
                                }
                            })
                            .collect();
                        let v = self.at_field(parts, at);
                        each(self, v, &mut stmts);
                    }
                    if stmts.is_empty() {
                        continue;
                    }
                    let mut run = TExpr {
                        kind: TK::Block(stmts, None),
                        ty: Ty::Unit,
                        span: at,
                    };
                    for (v, _) in held.iter().rev() {
                        let unit = TExpr {
                            kind: TK::Unit,
                            ty: Ty::Unit,
                            span: at,
                        };
                        let test = Self::tag_is(v, i, at);
                        let kind = TK::If(Box::new(test), Box::new(run), Box::new(unit));
                        run = TExpr {
                            kind,
                            ty: Ty::Unit,
                            span: at,
                        };
                    }
                    out.push(TStmt::Expr(run));
                }
            }
        } else if let Some(shapes) = self.shapes(&held) {
            for i in 0..shapes[0].len() {
                let parts = (held.iter().zip(&shapes))
                    .map(|((v, _), tys)| {
                        let kind = TK::Field(Box::new(v.clone()), i);
                        TExpr {
                            kind,
                            ty: tys[i].clone(),
                            span: v.span,
                        }
                    })
                    .collect();
                let v = self.at_field(parts, at);
                each(self, v, out);
            }
        }
        self.b.fields_at = outer;
        // A body checked once per field says what is wrong with it once.
        let mut i = said;
        while i < self.errors.len() {
            match self.errors[said..i].contains(&self.errors[i]) {
                true => drop(self.errors.remove(i)),
                false => i += 1,
            }
        }
    }
    /// A `break` or `continue` with no loop of its own inside a walk, which has none to leave.
    pub(super) fn exits_a_walk(&mut self, span: Span) -> bool {
        let inside = self.b.fields_at == Some(self.b.loops);
        if inside {
            self.said(span, &m::UNSUPPORTED_A_FIELDS_LOOP_RUNS, &[]);
        }
        inside
    }
    /// `P(e for pat in fields(..))`: struct `d` at `targs`, each field the value of `e` with
    /// that field's type expected and `pat` bound to the values' field there; `fields(P)` names
    /// the type and binds nothing (decision 28.9). `None` when `args` is not that form.
    pub(super) fn fields_ctor(
        &mut self,
        d: StructId,
        targs: &[Ty],
        args: &[CallArg],
        span: Span,
    ) -> Option<(Vec<TStmt>, Vec<CallArg>)> {
        let [a @ CallArg {
            label: None, at, ..
        }] = args
        else {
            return None;
        };
        let Some(next::Expr::Generator(c)) = a.written() else {
            return None;
        };
        let clauses: Vec<next::CompClause> = c.clauses().collect();
        let [clause] = &clauses[..] else {
            return None;
        };
        let values = self.reflected(&clause.iter()?)?;
        let (body, pat) = (c.body()?, clause.pattern()?);
        if clause.filters().next().is_some() {
            self.said(*at, &m::FIELDS_CONSTRUCTOR_GIVES_EVERY, &[]);
        }
        let own = self.items.s(d).name.clone();
        let mut written = Vec::new();
        for v in values {
            if let next::Expr::Name(n) = &v {
                let text = n.ident().map(|t| t.text().to_string()).unwrap_or_default();
                if self.lookup(&text).is_none()
                    && text.starts_with(|c: char| c.is_ascii_uppercase())
                {
                    if text != own {
                        let at = self.at(&v);
                        self.said(at, &m::FIELDS_HERE_NAMES_TYPE, &[&text, &own]);
                    }
                    continue;
                }
            }
            written.push(v);
        }
        let sub = Subst {
            tys: targs,
            sets: &[],
        };
        let ftys: Vec<Ty> = (self.items.s(d).fields.iter())
            .map(|(_, t)| sub.ty(t))
            .collect();
        let mut lets = Vec::new();
        let held = self.hold_values(&written, &mut lets);
        let shapes = match held.is_empty() {
            true => Some(Vec::new()),
            false => self.shapes(&held),
        };
        if let Some((v, t)) = (held.iter().zip(shapes.iter().flatten()))
            .find(|(_, s)| s.len() != ftys.len())
            .map(|((v, t), _)| (v.span, t.clone()))
        {
            let shown = self.show(&t);
            self.said(
                v,
                &m::TYPE_MISMATCH_FIELDS_HERE_WALKS_VALUES,
                &[&own, &shown],
            );
            return Some((lets, Vec::new()));
        }
        if held.is_empty() && !matches!(pat, next::Pattern::Wildcard(_)) {
            let at = self.at(&pat);
            let mut msg = Msg::verdict(
                m::TYPE_MISMATCH_FIELDS_OF_A_TYPE.code(),
                m::TYPE_MISMATCH_FIELDS_OF_A_TYPE.say(&[]),
            );
            msg.help = Some("write `_`, as in `P(read() for _ in fields(P))`".to_string());
            self.err(at, msg);
        }
        let shapes = shapes.unwrap_or_default();
        let mut out = Vec::new();
        for (i, fty) in ftys.iter().enumerate() {
            let parts: Vec<TExpr> = (held.iter().zip(&shapes))
                .map(|((v, _), tys)| {
                    let kind = TK::Field(Box::new(v.clone()), i);
                    TExpr {
                        kind,
                        ty: tys[i].clone(),
                        span: v.span,
                    }
                })
                .collect();
            let e = self.scoped_block(span, |cx, out| {
                if !parts.is_empty() {
                    let v = cx.at_field(parts, span);
                    cx.let_pattern(&pat, false, v, out);
                }
                let e = cx.expr(&body, Some(fty));
                Some(cx.coerce(e, fty))
            });
            out.push(CallArg {
                label: None,
                value: ArgValue::Checked(Box::new(e)),
                mutable: false,
                at: *at,
            });
        }
        Some((lets, out))
    }
}
