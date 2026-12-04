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
        if self.aka_args(&f, &recv, call, span) {
            return Self::error_node(span);
        }
        let Some((args, name)) = call.zip(getter) else {
            return self.call_fn(f, Some(recv), call.unwrap_or(&[]), span, want);
        };
        let v = self.call_fn(f, Some(recv), &[], span, None);
        let called = matches!(self.shallow(&v.ty), Ty::Fn(..) | Ty::Clo(_) | Ty::Error);
        if args.is_empty() && !called {
            self.getter_called(name, span);
            return Self::error_node(span);
        }
        self.call_value(v, args, span)
    }
    /// `x.len()`: a getter is read without `()` (R06.4.2), so the fix drops them.
    fn getter_called(&mut self, name: Called<'_>, span: Span) {
        let read = self.text(Span::new(span.start, name.span.end));
        let mut msg = Msg::verdict(
            cpl_diag::codes::NOT_CALLABLE,
            cpl_diag::msgs::check::GETTER_CALLED.say(&[&name.text]),
        );
        msg.help = Some(cpl_diag::msgs::check::READ_GETTER_BARE.say(&[&read]));
        msg.fixes.push(cpl_base::msg::Fix {
            title: format!("write `{read}`"),
            edits: vec![(
                self.b.item.at(Span::new(name.span.end, span.end)),
                String::new(),
            )],
        });
        self.err(span, msg);
    }
}
