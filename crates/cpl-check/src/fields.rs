//! Reflection: `for f in fields(x)` walks a value's fields, and `P(e for f in fields(..))`
//! builds one field by field, each unrolled into ordinary code (decisions 28.1, 28.6, 28.9).

use super::call::{ArgValue, CallArg};
use super::*;
use cpl_diag::msgs::check as m;

impl Infer<'_> {
    /// `fields(a, b)`'s values when `iter` is the walk: a call, with plain arguments, of the
    /// `@role(fields)` fn, found in [`Infer::name`]'s order, so a program's own `fields` wins.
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
    pub(super) fn said(
        &mut self,
        span: Span,
        msg: &cpl_diag::msgs::Msg,
        args: &[&dyn std::fmt::Display],
    ) {
        self.err(span, Msg::verdict(msg.code(), msg.say(args)));
    }
    /// The values walked, each checked and held in a temporary, with its type.
    fn hold_values(&mut self, values: &[next::Expr], out: &mut Vec<TStmt>) -> Vec<(TExpr, Ty)> {
        let mut held = Vec::new();
        for v in values {
            let at = self.at(v);
            let e = self.expr(v, None);
            let t = self.zonk(&e.ty);
            held.push((self.hold_as("$fields", e, t.clone(), at, out), t));
        }
        held
    }
    /// The type parameter every `held` value is, when the fn bounds its fields: the walk is
    /// checked once, its fields that parameter's walked fields (check.md 5.3a).
    /// A walk of parameters `ps`' fields in step: its number, each one's virtual parameter, and
    /// each `held` value's field at it.
    fn walked_parts(
        &mut self,
        ps: &[usize],
        held: &[(TExpr, Ty)],
    ) -> (u32, Vec<usize>, Vec<TExpr>) {
        let (w, vs) = self.walk_params(ps);
        let parts = (held.iter())
            .map(|(e, t)| {
                let k = ps.iter().position(|&p| Ty::Param(p) == self.shallow(t));
                TExpr {
                    kind: TK::Walked(Box::new(e.clone()), w),
                    ty: Ty::Param(vs[k.unwrap_or(0)]),
                    span: e.span,
                }
            })
            .collect();
        (w, vs, parts)
    }
    fn walked_of(&self, held: &[(TExpr, Ty)]) -> Option<Vec<usize>> {
        let mut ps: Vec<usize> = Vec::new();
        for (_, t) in held {
            let Ty::Param(p) = self.shallow(t) else {
                return None;
            };
            if !ps.contains(&p) {
                ps.push(p);
            }
        }
        let paired = |p: &usize| ps.iter().any(|q| q != p && self.partners(*p).contains(q));
        let one = ps.len() == 1 || ps.iter().all(paired);
        (ps.len() == 1 || one && ps.iter().all(|&p| self.bounds_fields(p))).then_some(ps)
    }
    /// The field types of each value walked together, or `None` once one has been reported.
    fn shapes(&mut self, held: &[(TExpr, Ty)]) -> Option<Vec<Vec<Ty>>> {
        let mut shapes: Vec<Vec<Ty>> = Vec::new();
        for (e, t) in held {
            if self.mentions_error(t) {
                return None;
            }
            // Parameters' fields walk in step only as a field-wise bound pairs them (R08.2.13).
            if matches!(self.shallow_ref(t), Ty::Param(_)) {
                let shown = self.show(t);
                let text = format!("the fields of `{shown}` are walked in step with another type's, which no bound pairs them with");
                let mut msg = Msg::verdict(cpl_diag::codes::MISSING_IMPL, text);
                msg.help = Some(format!(
                    "pair them in a field-wise bound: `where fields({shown}): Tr<fields(U)>`"
                ));
                self.err(e.span, msg);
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
                    let said = self.fail(span, Unbuilt::Expression { kind });
                    return Self::error_said(span, said);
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
        body: impl FnMut(&mut Self, &mut Vec<TStmt>),
        at: Span,
        out: &mut Vec<TStmt>,
    ) {
        let held = self.hold_values(values, out);
        let ((), said) = self.said_in(|cx| cx.fields_each(pat, &held, body, at, out));
        // A body checked once per field says what is wrong with it once.
        let mut once: Vec<Msg> = Vec::new();
        for m in said {
            if !once.contains(&m) {
                once.push(m);
            }
        }
        self.sink.say_all(once);
    }
    /// `body` checked once per field of the `held` values, under `pat`.
    fn fields_each(
        &mut self,
        pat: &next::Pattern,
        held: &[(TExpr, Ty)],
        mut body: impl FnMut(&mut Self, &mut Vec<TStmt>),
        at: Span,
        out: &mut Vec<TStmt>,
    ) {
        let outer = self.b.env.fields_at.replace(self.b.env.loops);
        let mut copies = Vec::new();
        let mut each = |cx: &mut Self, v: TExpr, out: &mut Vec<TStmt>| {
            let mark = cx.b.recorded.mark();
            let b = cx.scoped_block(at, |cx, out| {
                cx.let_pattern(pat, false, v, out);
                body(cx, out);
                None
            });
            copies.push(cx.b.recorded.since(mark));
            out.push(TStmt::Expr(b));
        };
        let first = self.shallow_ref(&held[0].1);
        let variants = match &first {
            Ty::Struct(e, targs, _) if !self.items.s(*e).variants.is_empty() => {
                Some((*e, targs.clone()))
            }
            _ => None,
        };
        if let Some((e, targs)) = variants {
            if let Some((v, t)) = held.iter().find(|(_, t)| self.zonk(t) != self.zonk(first)) {
                let (this, first) = (self.show(t), self.show(first));
                self.said(
                    v.span,
                    &m::TYPE_MISMATCH_FIELDS_WALKS_VALUES_OF,
                    &[&this, &first],
                );
            } else {
                self.fields_variants(e, &targs, held, &mut each, at, out);
            }
        } else if let Some(ps) = self.walked_of(held) {
            let (w, _, parts) = self.walked_parts(&ps, held);
            let val = self.at_field(parts, at);
            let mut body = Vec::new();
            each(self, val, &mut body);
            out.push(TStmt::Walk(w, Ty::Param(ps[0]), body));
        } else if let Some(shapes) = self.shapes(held) {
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
        self.b.env.fields_at = outer;
        self.b.recorded.per_field(copies);
    }
    /// The walk over `held` values of enum `e`: per variant, its fields' checks under a test of
    /// every value's tag.
    fn fields_variants(
        &mut self,
        e: StructId,
        targs: &[Ty],
        held: &[(TExpr, Ty)],
        each: &mut impl FnMut(&mut Self, TExpr, &mut Vec<TStmt>),
        at: Span,
        out: &mut Vec<TStmt>,
    ) {
        for i in 0..self.items.s(e).variants.len() {
            let (p, tys) = self.variant_tys(e, targs, i);
            let mut stmts = Vec::new();
            for (k, fty) in tys.iter().enumerate() {
                let parts = (held.iter())
                    .map(|(v, _)| {
                        let kind = TK::Payload(Box::new(v.clone()), i);
                        let ty = Ty::Struct(p, targs.to_vec(), Vec::new());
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
    /// A `break` or `continue` with no loop of its own inside a walk, which has none to leave.
    pub(super) fn exits_a_walk(&mut self, span: Span) -> bool {
        let inside = self.b.env.fields_at == Some(self.b.env.loops);
        if inside {
            self.said(span, &m::UNSUPPORTED_A_FIELDS_LOOP_RUNS, &[]);
        }
        inside
    }
    /// Whether `args` is `(e for pat in fields(..))`, the one argument of a field-wise build.
    fn fields_form(&self, args: &[CallArg]) -> bool {
        let [a @ CallArg { label: None, .. }] = args else {
            return false;
        };
        let Some(next::Expr::Generator(c)) = a.written() else {
            return false;
        };
        let clauses: Vec<next::CompClause> = c.clauses().collect();
        matches!(&clauses[..], [one] if one.iter().is_some_and(|i| self.reflected(&i).is_some()))
    }
    /// `T(e for pat in fields(..))` with `T` the body's `i`-th type parameter: checked once
    /// and built by link at each field (R08.2.13). `None` when `args` is not that form.
    pub(super) fn param_fields_ctor(
        &mut self,
        i: usize,
        args: &[CallArg],
        span: Span,
        want: Option<&Ty>,
    ) -> Option<TExpr> {
        if !self.fields_form(args) {
            return None;
        }
        if let Some(e) = self.walked_ctor(i, args, span) {
            return Some(e);
        }
        let Ty::Struct(d, targs, sets) = self.shallow(&Ty::Param(i)) else {
            let kind = "a field-wise build of this form".to_string();
            let said = self.fail(span, Unbuilt::Expression { kind });
            return Some(Self::error_said(span, said));
        };
        let (lets, parts) = self.fields_ctor(d, &targs, args, span)?;
        let e = self.construct(d, targs, sets, &parts, span, want);
        let ty = e.ty.clone();
        let kind = TK::Block(lets, Some(Box::new(e)));
        Some(TExpr { kind, ty, span })
    }
    /// `T(e for pat in fields(T))` with the fn bounding `T`'s fields: `e` checked once, at
    /// a walked field of `T`, and built at each field by link (check.md 5.3a). Walks of values
    /// are not this form yet.
    fn walked_ctor(&mut self, i: usize, args: &[CallArg], span: Span) -> Option<TExpr> {
        let [CallArg {
            label: None, at, ..
        }] = args
        else {
            return None;
        };
        let Some(next::Expr::Generator(c)) = args[0].written() else {
            return None;
        };
        let clauses: Vec<next::CompClause> = c.clauses().collect();
        let [clause] = &clauses[..] else {
            return None;
        };
        let values = self.reflected(&clause.iter()?)?;
        let (body, pat) = (c.body()?, clause.pattern()?);
        let by_type = values.iter().all(|v| self.names_param(v, i));
        if clause.filters().next().is_some()
            || by_type && !matches!(pat, next::Pattern::Wildcard(_))
        {
            return None;
        }
        let mut lets = Vec::new();
        let held = match by_type {
            true => Vec::new(),
            false => self.hold_values(&values, &mut lets),
        };
        let mut ps = vec![i];
        for (_, t) in &held {
            let Ty::Param(p) = self.shallow(t) else {
                return None;
            };
            if p != i && !self.partners(i).contains(&p) {
                return None;
            }
            ps.extend((!ps.contains(&p)).then_some(p));
        }
        let (w, vs, parts) = self.walked_parts(&ps, &held);
        let each = self.walk_field(*at, parts, (&pat, &body), &Ty::Param(vs[0]), Why::Walked(i));
        let build = TExpr {
            kind: TK::WalkBuild(w, Ty::Param(i), Box::new(each)),
            ty: Ty::Param(i),
            span,
        };
        if lets.is_empty() {
            return Some(build);
        }
        let kind = TK::Block(lets, Some(Box::new(build)));
        Some(TExpr {
            kind,
            ty: Ty::Param(i),
            span,
        })
    }
    /// Whether `v` is the name of the body's `i`-th type parameter.
    fn names_param(&self, v: &next::Expr, i: usize) -> bool {
        let next::Expr::Name(n) = v else {
            return false;
        };
        let text = n.ident().map(|t| t.text().to_string()).unwrap_or_default();
        self.lookup(&text).is_none()
            && (self.b.env.syms.of(self.syms, &text))
                .is_some_and(|s| self.b.generics.get(i) == Some(&s))
    }
    /// Whether the type written `n` is struct `d`, by its name.
    fn names_built(&mut self, n: &str, d: StructId) -> bool {
        self.struct_named(self.b.module, n) == Some(d)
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
                    if !self.names_built(&text, d) {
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
        let (mut out, mut copies) = (Vec::new(), Vec::new());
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
            let mark = self.b.recorded.mark();
            let e = self.walk_field(span, parts, (&pat, &body), fty, Why::Field(d, i));
            copies.push(self.b.recorded.since(mark));
            out.push(CallArg {
                label: None,
                value: ArgValue::Checked(Box::new(e)),
                mutable: false,
                at: *at,
                label_at: None,
                label_id: None,
                id: None,
            });
        }
        self.b.recorded.per_field(copies);
        Some((lets, out))
    }

    /// One field's value in a field walk.
    fn walk_field(
        &mut self,
        span: Span,
        parts: Vec<TExpr>,
        (pat, body): (&next::Pattern, &next::Expr),
        fty: &Ty,
        why: Why,
    ) -> TExpr {
        self.scoped_block(span, |cx, out| {
            if !parts.is_empty() {
                let v = cx.at_field(parts, span);
                cx.let_pattern(pat, false, v, out);
            }
            let e = cx.expr(body, Some(fty));
            Some(cx.coerce(e, fty, why))
        })
    }
}

/// A bound owed: its type, the trait, where it was asked, and why.
type Owed = (Ty, decls::TraitRef, cpl_base::ids::SourceId, Origin);

impl Infer<'_> {
    /// `f`'s field-wise bounds `fields(T): Tr` (R08.2.13), owed at this call.
    pub(super) fn owe_fields(&mut self, f: &FnRef, sub: &Subst<'_>, span: Span) {
        for b in &self.items.f(f.decl).field_bounds {
            let args = b.tr.args.iter().map(|a| sub.ty(a)).collect();
            let r = decls::TraitRef { tr: b.tr.tr, args };
            self.owe(f.targs[b.param].clone(), r, span, Origin::Fields);
        }
    }
    /// Takes the field-wise bounds out of `pending` and meets those whose type is known by now;
    /// the rest wait, and their count is returned.
    pub(super) fn meet_fields(&mut self, pending: &mut Vec<Owed>) -> usize {
        let (owed, rest) = std::mem::take(pending)
            .into_iter()
            .partition(|o: &Owed| o.3 == Origin::Fields);
        *pending = rest;
        let mut waiting = 0;
        for (t, r, span, why) in owed {
            let open = |a: &Ty| matches!(a, Ty::Walked(x, _) if self.unknown(x));
            if self.unknown(&t) || r.args.iter().any(open) {
                self.b.close.obligations.push((t, r, span, why));
                waiting += 1;
            } else {
                let t = self.zonk(&self.concrete(&t));
                self.fieldwise(&t, &r, span);
            }
        }
        waiting
    }
    /// Meets `fields(t): r`, asked at `span`: each field of the struct `t` meets `r`, and a
    /// parameter's fields meet it by the body's own field-wise bound (R08.2.13). Any other
    /// type is left to the walk, which says what it cannot walk.
    pub(super) fn fieldwise(&mut self, t: &Ty, r: &decls::TraitRef, span: cpl_base::ids::SourceId) {
        let tr = self.items.t(r.tr).name.clone();
        if let Ty::Param(i) = t {
            let fd = self.b.decl.map(|d| self.items.f(d));
            if fd.is_some_and(|fd| fd.field_bounds.iter().any(|b| b.param == *i && b.tr == *r)) {
                return;
            }
            let shown = self.show(t);
            let text = format!("the fields of `{shown}` are not known to implement `{tr}`");
            let msg = Msg::verdict(cpl_diag::codes::MISSING_IMPL, text);
            let help = format!("add `where fields({shown}): {tr}` to this fn");
            self.say(span, msg, Some(help));
            return;
        }
        let Some((s, tys)) = self.field_tys(t) else {
            return;
        };
        let Some(paired) = self.paired_fields(t, &tys, r, span.clone()) else {
            return;
        };
        for (k, ft) in tys.iter().enumerate() {
            let ft = self.zonk(&self.concrete(ft));
            let args = (r.args.iter().zip(&paired))
                .map(|(a, p)| {
                    p.as_ref()
                        .map_or(a.clone(), |fs| self.zonk(&self.concrete(&fs[k])))
                })
                .collect();
            let r = &decls::TraitRef { tr: r.tr, args };
            let tr = self.show_trait(r);
            if self.mentions_error(&ft) || self.impls().holds(&ft, r) {
                continue;
            }
            let mut params = std::collections::BTreeSet::new();
            cpl_ty::ty::params_in(&ft, &mut params);
            if self.unknown(&ft) || !params.is_empty() {
                (self.b.close.obligations).push((ft, r.clone(), span.clone(), Origin::Bound));
                continue;
            }
            let decl = self.items.s(s);
            let (name, at) = (self.items.text(decl.fields[k].0), decl.field_at[k].clone());
            let shown = self.show(&ft);
            let tuple = self.is_tuple(s);
            let field = match tuple {
                true => format!("item {} of `{}`", k + 1, self.show(t)),
                false => format!("field `{name}` of `{}`", decl.name),
            };
            let text = format!("{field} is a `{shown}`, which does not implement `{tr}`");
            let mut msg = Msg::at(span, Msg::verdict(cpl_diag::codes::MISSING_IMPL, text));
            if !tuple {
                msg.labels.push((at, format!("`{name}: {shown}`")));
            }
            msg.help = Some(format!("`fields(..): {tr}` asks it of every field"));
            self.push_said(msg);
            return;
        }
    }
    /// For each argument of `r` that is another type's fields (`FromOp<fields(T)>`), those
    /// fields, which pair with `t`'s fields one by one; None, said, when the counts differ, or
    /// unsaid when that type is not a struct by now.
    fn paired_fields(
        &mut self,
        t: &Ty,
        fields: &[Ty],
        r: &decls::TraitRef,
        span: cpl_base::ids::SourceId,
    ) -> Option<Vec<Option<Vec<Ty>>>> {
        let mut paired = Vec::new();
        for a in &r.args {
            let Ty::Walked(x, _) = a else {
                paired.push(None);
                continue;
            };
            let x = self.zonk(&self.concrete(x));
            let (_, fs) = self.field_tys(&x)?;
            if fs.len() != fields.len() {
                let (text, help) = self.field_count_mismatch(t, fields, &x, fs.len());
                let msg = Msg::verdict(cpl_diag::codes::MISSING_IMPL, text);
                self.say(span, msg, Some(help.into()));
                return None;
            }
            paired.push(Some(fs));
        }
        Some(paired)
    }
    fn field_count_mismatch(
        &self,
        t: &Ty,
        fields: &[Ty],
        x: &Ty,
        count: usize,
    ) -> (String, &'static str) {
        let target = self.show(x);
        if fields.len() == 1
            && matches!(self.shallow(t), Ty::Struct(s, ..) if self.is_tuple(s))
            && count > 1
            && self
                .field_tys(&fields[0])
                .is_some_and(|(_, inner)| inner.len() == count)
        {
            let packed = self.show(&fields[0]);
            return (
                format!("`{packed}` counts as one item, but `{target}` has {count} fields"),
                "pass the items separately, one for each field, in order",
            );
        }
        let n = fields.len();
        let plural = if n == 1 { "" } else { "s" };
        (
            format!(
                "`{}` has {n} field{plural} and `{target}` has {count}",
                self.show(t)
            ),
            "the two types need the same number of fields to pair them in order",
        )
    }
    /// `r` as a bound names it: `Eq`, or `FromOp<Int>`.
    pub(super) fn show_trait(&self, r: &decls::TraitRef) -> String {
        let decl = self.items.t(r.tr);
        let name = &decl.name;
        // Associated outputs are inferred, never written as trait inputs.
        let inputs = decl.inputs(&r.args);
        if inputs.is_empty() {
            return name.clone();
        }
        let args: Vec<String> = inputs
            .iter()
            .map(|a| {
                if self.unknown(a) {
                    "_".to_owned()
                } else {
                    self.show(a)
                }
            })
            .collect();
        format!("{name}<{}>", args.join(", "))
    }
}
