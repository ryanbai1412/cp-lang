//! Getters: methods read like fields, without `()` (R06.4.2).
use super::call::CallArg;
use super::member::Called;
use super::*;

impl Infer<'_> {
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
        let (TArg::Value(r) | TArg::Mut(r)) = &recv;
        self.explain_by(&r.ty, span);
        if let Some(said) = self.aka_args(&f, &recv, call, span) {
            return Self::error_said(span, said);
        }
        let Some((args, name)) = call.zip(getter) else {
            let decl = f.decl;
            let (TArg::Value(x) | TArg::Mut(x)) = &recv;
            let at = Some((x.span, x.ty.clone()));
            let (v, mut said) =
                self.said_in(|cx| cx.call_fn(f, Some(recv), call.unwrap_or(&[]), span, want));
            self.keyed_count(decl, at, call, span, &mut said);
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
            msg.fixes.push(cpl_base::msg::Fix {
                title: format!("write `{read}`"),
                edits: vec![(
                    self.b.item.at(Span::new(name.span.end, span.end)),
                    format!("[{inner}]"),
                )],
            });
        }
        let said = self.fail(span, msg);
        Self::error_said(span, said)
    }
    /// `x.len()`: a getter or a field is read without `()` (R06.4.2), so the fix drops them.
    fn called_bare(&mut self, name: Called<'_>, said: cpl_diag::msgs::Msg, span: Span) -> TExpr {
        let read = self.text(Span::new(span.start, name.span.end));
        let mut msg = Msg::verdict(cpl_diag::codes::NOT_CALLABLE, said.say(&[&name.text]));
        msg.help = Some(cpl_diag::msgs::check::READ_GETTER_BARE.say(&[&read]));
        msg.fixes.push(cpl_base::msg::Fix {
            title: format!("write `{read}`"),
            edits: vec![(
                self.b.item.at(Span::new(name.span.end, span.end)),
                String::new(),
            )],
        });
        let said = self.fail(span, msg);
        Self::error_said(span, said)
    }
}
