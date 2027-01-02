//! Getters: methods read like fields, without `()` (R06.4.2).
use super::call::CallArg;
use super::member::Called;
use super::*;

impl Infer<'_> {
    pub(super) fn resolved_method(
        &mut self,
        f: FnRef,
        recv: TExpr,
        (name, span): (Called, Span),
        call: Option<&[CallArg]>,
        want: Option<&Ty>,
        walked: bool,
    ) -> TExpr {
        let method = f.decl;
        self.resolve_member(
            name,
            Resolution::Method {
                fn_: method,
                targs: f.targs.clone(),
            },
        );
        let fd = self.items.f(method);
        let getter = fd.getter || walked;
        if call.is_none() && !getter {
            if let (SelfMode::Value, Some(Ty::Fn(params, ..))) =
                (fd.self_mode, want.map(|ty| self.shallow_ref(ty)))
            {
                return self.bound_method(f, recv, want, params.len(), span);
            }
            let mut msg = if fd.params.is_empty() {
                let expr = self.text(span);
                Msg::verdict(
                    cpl_diag::codes::TYPE_MISMATCH,
                    format!("`{}` is a method: call it with `{expr}()`", name.text),
                )
            } else {
                Msg::verdict(
                    cpl_diag::codes::UNKNOWN_FIELD,
                    format!("`{}` is a method: call it with `()`", name.text),
                )
            };
            // A bound method has already returned above. Only insert a
            // call when every explicit parameter can take its default.
            if fd.params.iter().all(|p| p.default.is_some()) {
                let insert = Span::new(name.span.end, name.span.end);
                let written = format!("{}()", self.text(span));
                msg.fixes.push(cpl_base::msg::Fix::write(
                    &written,
                    None,
                    vec![(self.b.item.at(insert), "()".into())],
                ));
            }
            return Self::error_said(span, self.fail(span, msg));
        }
        let getter = (getter && fd.params.is_empty()).then_some(name);
        let apply = |cx: &mut Self, recv| {
            let recv = cx.recv_arg(method, recv, span);
            cx.call_method(f, recv, getter, call, span, want)
        };
        if fd.self_mode == SelfMode::Mut && self.cell_receiver(&recv) {
            let at = recv.span;
            let mut pre = Vec::new();
            let lent = self.receiver_cells(&recv, &mut pre);
            return self.on_lent_receiver(lent, pre, at, span, apply);
        }
        apply(self, recv)
    }

    /// A method call; a getter with nothing to pass is read like a field, so `()` after it calls
    /// what it reads (R01.8.7, R02.6.6).
    pub(super) fn call_method(
        &mut self,
        f: FnRef,
        recv: TArg,
        getter: Option<Called<'_>>,
        call: Option<&[CallArg]>,
        span: Span,
        want: Option<&Ty>,
    ) -> TExpr {
        let r = recv.expr();
        self.explain_by(&r.ty, span);
        if let Some(said) = self.aka_args(&f, &recv, call, span) {
            return Self::error_said(span, said);
        }
        let Some((args, name)) = call.zip(getter) else {
            let decl = f.decl;
            let at = (r.span, r.ty.clone());
            let (v, mut said) =
                self.said_in(|cx| cx.call_fn(f, Some(recv), call.unwrap_or(&[]), span, want));
            self.fold_diagnostics(decl, at.0, call.unwrap_or_default(), span, &mut said);
            self.keyed_count(decl, Some(at), call, span, &mut said);
            self.sink.say_all(said);
            return v;
        };
        let v = self.call_fn(f, Some(recv), &[], span, None);
        let called = matches!(
            self.shallow_ref(&v.ty),
            Ty::Fn(..) | Ty::Clo(_) | Ty::Error(_)
        );
        if args.is_empty() && !called {
            return self.called_bare(name, cpl_diag::msgs::check::GETTER_CALLED, span);
        }
        self.call_value(v, args, span)
    }
    /// `s.chars()`: a field whose value is no fn is read without `()` as well (R02.6.6).
    pub(super) fn call_field(
        &mut self,
        f: TExpr,
        name: Called<'_>,
        args: &[CallArg],
        span: Span,
    ) -> TExpr {
        let called = matches!(
            self.shallow_ref(&f.ty),
            Ty::Fn(..) | Ty::Clo(_) | Ty::Error(_)
        );
        if called {
            return self.call_value(f, args, span);
        }
        if !args.is_empty() {
            return self.field_called_with(f, name, span);
        }
        self.called_bare(name, cpl_diag::msgs::check::FIELD_CALLED, span)
    }
    /// `r.dist(v)`: say the field's type, and when it is indexed, that `r.dist[v]` reads it.
    fn field_called_with(&mut self, f: TExpr, name: Called<'_>, span: Span) -> TExpr {
        let shown = self.show(&f.ty);
        let mut msg = Msg::verdict(
            cpl_diag::codes::NOT_CALLABLE,
            cpl_diag::msgs::check::FIELD_CALLED_WITH.say(&[&name.text, &shown]),
        );
        let parens = self.text(Span::new(name.span.end, span.end));
        let inner = parens
            .trim()
            .strip_prefix('(')
            .and_then(|p| p.strip_suffix(')'));
        if let (Some(inner), Some(_)) = (inner, self.cell_of(&f.ty)) {
            let field = self.text(Span::new(span.start, name.span.end));
            let read = format!("{field}[{inner}]");
            msg.help = Some(cpl_diag::msgs::check::INDEX_FIELD.say(&[&read]));
            msg.fixes.push(cpl_base::msg::Fix::write(
                &read,
                None,
                vec![(
                    self.b.item.at(Span::new(name.span.end, span.end)),
                    format!("[{inner}]"),
                )],
            ));
        }
        let said = self.fail(span, msg);
        Self::error_said(span, said)
    }
    /// `x.len()`: a getter or a field is read without `()` (R06.4.2), so the fix drops them.
    fn called_bare(&mut self, name: Called<'_>, said: cpl_diag::msgs::Msg, span: Span) -> TExpr {
        let read = self.text(Span::new(span.start, name.span.end));
        let mut msg = Msg::verdict(cpl_diag::codes::NOT_CALLABLE, said.say(&[&name.text]));
        msg.help = Some(cpl_diag::msgs::check::READ_GETTER_BARE.say(&[&read]));
        msg.fixes.push(cpl_base::msg::Fix::write(
            &read,
            None,
            vec![(
                self.b.item.at(Span::new(name.span.end, span.end)),
                String::new(),
            )],
        ));
        let said = self.fail(span, msg);
        Self::error_said(span, said)
    }
}

impl Infer<'_> {
    /// A getter from a tuple to the same tuple can read a record positionally.
    /// Keep the original labels on the result.
    pub(super) fn positional_getter(&self, rt: &Ty, name: Called<'_>) -> Option<Ty> {
        let Ty::Struct(record, parts, sets) = rt else {
            return None;
        };
        if !sets.is_empty() || self.shapes.record_fields(*record)?.len() != parts.len() {
            return None;
        }
        let tuple = Ty::Struct(self.shapes.tuple(parts.len())?, parts.clone(), Vec::new());
        let decls::Named::Fn(f) = self.extension(&tuple, name)? else {
            return None;
        };
        let fd = self.items.f(f);
        (fd.getter
            && fd.params.is_empty()
            && fd.self_mode == decls::SelfMode::Value
            && fd.lends.as_deref() == Some(&[0])
            && !fd.self_owned
            && fd.self_ty.as_ref() == Some(&fd.ret)
            && matches!(&fd.ret, Ty::Struct(d, ..) if self.is_tuple(*d))
            && self.self_fits(f, &tuple))
        .then_some(tuple)
    }

    /// Bind both sides of the call once so reads of the result keep the source loan.
    pub(super) fn record_getter(
        &mut self,
        recv: TExpr,
        rt: &Ty,
        tuple: Ty,
        name: Called,
        span: Span,
    ) -> TExpr {
        let projected = TExpr {
            span: recv.span,
            kind: TK::Positional(Box::new(recv)),
            ty: tuple.clone(),
        };
        let mut pre = Vec::new();
        let read = self.hold(projected, "$tuple", &mut pre);
        let value = self.member_on(read, name, None, span, None, &[]);
        if self.top_error(&value.ty).is_some() {
            return value;
        }
        let base = self.hold(value, "$fields", &mut pre);
        let Ty::Struct(_, parts, _) = rt else {
            unreachable!()
        };
        let fields = parts
            .iter()
            .enumerate()
            .map(|(i, ty)| TExpr {
                kind: TK::Field(Box::new(base.clone()), i),
                ty: ty.clone(),
                span,
            })
            .collect();
        let result = TExpr {
            kind: TK::Struct(fields),
            ty: rt.clone(),
            span,
        };
        super::expr::block(pre, result)
    }
}
