//! Rewrites of the old sequence fold forms (R07.9.2, decision 550).
use super::call::CallArg;
use super::member::Called;
use super::*;

impl Infer<'_> {
    /// The old free form placed the operator before the sequence.
    pub(super) fn op_first(
        &self,
        name: Called<'_>,
        base: Span,
        call: Option<&[CallArg]>,
        span: Span,
    ) -> Option<cpl_base::msg::Fix> {
        let [seq] = call? else { return None };
        if name.span.end > base.start || seq.mutable || seq.label.is_some() {
            return None;
        }
        let (tr, method) = self.names.free_form(self.b.module, name.sym?)?;
        let fd = self.items.f(*self.items.t(tr).methods.get(&method)?);
        if !cpl_diag::habits::sequence_fold(&fd.item.module, &fd.name) {
            return None;
        }
        // Only bare operators and names can trade places with the sequence.
        let value = seq.written()?;
        let outer = value.syntax().ancestors().find_map(next::CallExpr::cast)?;
        let first = outer.args()?.args().next()?.value()?;
        if outer.syntax().span() != span
            || !matches!(first, next::Expr::OpValue(_) | next::Expr::Name(_))
        {
            return None;
        }
        let op = self.text(base);
        let mut receiver = self.text(self.at(value));
        if !super::member::postfix_safe(&receiver) {
            receiver = format!("({receiver})");
        }
        let replacement = format!("{receiver}.{}({op})", fd.name);
        Some(cpl_base::msg::Fix::replace(
            self.b.item.at(span),
            &replacement,
        ))
    }

    pub(super) fn fold_fix(
        &self,
        decl: FnId,
        recv: Span,
        args: &[CallArg],
        span: Span,
        msg: &mut Msg,
    ) {
        use cpl_diag::{codes, habits};
        let fd = self.items.f(decl);
        if recv.start != span.start
            || !habits::sequence_fold(&fd.item.module, &fd.name)
            || args.iter().any(|a| a.mutable)
        {
            return;
        }
        let (op, seed) = match args {
            [op] if msg.code == codes::MISSING_IMPL
                && msg.at.as_ref() == Some(&self.b.item.at(span)) =>
            {
                (op, None)
            }
            // Swapping arguments must not reorder two evaluations with effects.
            [op, init]
                if matches!(msg.code, codes::WRONG_ARG_COUNT | codes::UNKNOWN_ARG_NAME)
                    && matches!(init.label.as_deref(), None | Some("init"))
                    && matches!(init.written(), Some(next::Expr::Literal(_))) =>
            {
                (op, Some(self.text(init.value_at())))
            }
            [] | [_] | [_, _] | [_, _, _, ..] => return,
        };
        if op.label.is_some()
            || !matches!(
                op.written(),
                Some(next::Expr::Name(_) | next::Expr::Lambda(_))
            )
        {
            return;
        }
        if let Some(next::Expr::Name(_)) = op.written() {
            let name = self.text(op.value_at());
            let function = match self.lookup(&name) {
                Some((_, ty)) => matches!(self.shallow_ref(&ty), Ty::Fn(..) | Ty::Clo(_)),
                None => self.fn_named(self.b.module, &name).is_some_and(|id| {
                    let f = self.items.f(id);
                    seed.is_some() || !habits::fold_operator(&f.item.module, &f.name)
                }),
            };
            if !function {
                return;
            }
        }
        if seed.is_none() {
            let reason = &cpl_diag::msgs::check::EMPTY_FOLD_NO_IDENTITY_FOLD_TAKES_AN_OP;
            msg.code = reason.code();
            msg.text = reason.say(&[]);
            msg.help = None;
        }
        let replacement =
            habits::fold_call(&self.text(recv), &self.text(op.value_at()), seed.as_deref());
        msg.fixes.push(cpl_base::msg::Fix::replace(
            self.b.item.at(span),
            &replacement,
        ));
    }
}
