//! How a check reports: its errors, and its decisions as `log` events
//! (plan/next/design/signals.md 4.2).
use super::*;
use cpl_ty::ty::{Cause, DiagRef, Layer};

impl Infer<'_> {
    /// Unifies `a` with `b`, showing the pair and the outcome at `unify=trace`.
    pub(super) fn unify(&mut self, a: &Ty, b: &Ty) -> bool {
        let ok = self.unify_now(a, b);
        let log = self.body_log();
        cpl_base::ev!(
            log,
            Unify,
            Trace,
            "pair",
            a = self.show(a),
            b = self.show(b),
            ok = ok
        );
        ok
    }
    /// What became of variable `x`, with its origin, at `check=debug`: `var.failed` when it
    /// remembers a failure, `var.int` when `close` defaults it.
    pub(super) fn trace_var(&self, what: &'static str, x: usize) {
        let log = self.body_log();
        let origin = &self.b.solver.tys[x].origin;
        cpl_base::ev!(
            log,
            Check,
            Debug,
            what,
            var = x,
            kind = format!("{:?}", origin.kind),
            at = origin.at.span.start,
            cause = format!("{:?}", self.b.solver.tys[x].failed)
        );
    }
    /// A bound the solver took up, with what became of it, at `check=trace`.
    pub(super) fn trace_bound(&self, what: &'static str, t: &Ty, r: &decls::TraitRef, got: &str) {
        let log = self.body_log();
        cpl_base::ev!(
            log,
            Check,
            Trace,
            what,
            ty = self.show(t),
            tr = &*self.items.t(r.tr).name,
            args = (r.args.iter().map(|a| self.show(a)))
                .collect::<Vec<_>>()
                .join(", "),
            got = got
        );
    }
    #[track_caller]
    pub(super) fn err(&mut self, span: Span, msg: impl Into<Msg>) {
        self.say(self.b.item.at(span), msg, None);
    }
    #[track_caller]
    pub(super) fn err_help(&mut self, span: Span, msg: impl Into<Msg>, help: Option<String>) {
        self.say(self.b.item.at(span), msg, help);
    }
    #[track_caller]
    pub(super) fn err_help_at(&mut self, at: SourceId, msg: impl Into<Msg>, help: Option<String>) {
        self.say(at, msg, help);
    }
    /// Says `msg` at `span` and returns the cause of the type that fails there.
    #[track_caller]
    pub(super) fn fail(&mut self, span: Span, msg: impl Into<Msg>) -> Cause {
        self.say(self.b.item.at(span), msg, None)
    }
    /// [`Self::fail`] with a help line.
    #[track_caller]
    pub(super) fn fail_help(
        &mut self,
        span: Span,
        msg: impl Into<Msg>,
        help: Option<String>,
    ) -> Cause {
        self.say(self.b.item.at(span), msg, help)
    }
    /// What an expression that was diagnosed or refused becomes. An operation on it is the
    /// error node again and says nothing more, so one fault is one diagnostic.
    pub(super) fn error_said(span: Span, cause: Cause) -> TExpr {
        TExpr {
            kind: TK::Error,
            ty: Ty::Error(cause),
            span,
        }
    }
    pub(super) fn discard_as_value(&mut self, span: Span) -> TExpr {
        let msg = &cpl_diag::msgs::check::DISCARD_AS_VALUE;
        let cause = self.fail_help(
            span,
            Msg::verdict(msg.code(), msg.say(&[])),
            Some(
                "write a value here, or use `_ => ...` for a lambda that ignores its argument"
                    .into(),
            ),
        );
        Self::error_said(span, cause)
    }
    pub(super) fn misplaced_cpp(&mut self, span: Span) -> TExpr {
        let msg = &cpl_diag::msgs::check::CPP_FN_S_WHOLE;
        let cause = self.fail(span, Msg::verdict(msg.code(), msg.say(&[])));
        Self::error_said(span, cause)
    }
    pub(super) fn unbuilt_expr(&mut self, e: &next::Expr, span: Span) -> TExpr {
        let kind = cpl_items::kind_name(e);
        let said = self.fail(span, cpl_base::unbuilt::Unbuilt::Expression { kind });
        self.check_parts(e);
        Self::error_said(span, said)
    }
    /// The error node of a part the parser could not read, and said so.
    pub(super) fn unread(&self, span: Span) -> TExpr {
        Self::error_said(span, Cause::Parse(self.b.item.at(span)))
    }
    /// The cause of an error no diagnostic says: what nothing observed at `span` (check.md 4.2).
    #[track_caller]
    pub(super) fn unsaid(&self, span: Span) -> Cause {
        self.unobserved(self.b.item.at(span))
    }
    /// What nothing observed at `at`: inside parse damage, that damage's.
    #[track_caller]
    pub(super) fn unobserved(&self, at: SourceId) -> Cause {
        cpl_base::ev!(
            self.log,
            Check,
            Debug,
            "error.unobserved",
            at = at.span.start,
            by = std::panic::Location::caller().to_string()
        );
        match self.sink.damage_over(&at) {
            Some(d) => Cause::Parse(d.clone()),
            None => (self.sink.explained_over(&at).cloned()).unwrap_or(Cause::Unobserved(at)),
        }
    }
    /// What stays open in a call on `t`, a value holding an error, is that error's.
    pub(super) fn explain_by(&mut self, t: &Ty, span: Span) {
        if let Some(cause) = self.error_cause(t) {
            self.sink.explain(self.b.item.at(span), cause);
        }
    }
    /// Why `t` is or holds an error, or else that nothing at `span` said so.
    pub(super) fn error_of(&self, t: &Ty, span: Span) -> Cause {
        self.error_cause(t).unwrap_or_else(|| self.unsaid(span))
    }
    /// The error node of a shape the checker ruled out before: nothing says it.
    pub(super) fn unsaid_node(&self, span: Span) -> TExpr {
        Self::error_said(span, self.unsaid(span))
    }
    /// A bracket the source never closes is parse damage: what is open inside it is that damage's.
    pub(super) fn damage_unclosed(&mut self, e: &next::Expr, span: Span) {
        let unclosed = matches!(e, next::Expr::List(l) if l.unclosed())
            || matches!(e, next::Expr::Comp(c) if c.unclosed())
            || matches!(e, next::Expr::Call(c) if c.args().is_none_or(|a| a.unclosed()))
            || matches!(e, next::Expr::Index(i) if i.unclosed());
        if unclosed {
            self.sink.damage(self.b.item.at(span));
        }
    }
    #[track_caller]
    pub(super) fn say(&mut self, at: SourceId, msg: impl Into<Msg>, help: Option<String>) -> Cause {
        let mut msg = Msg::at(at, msg);
        if help.is_some() {
            msg.help = help;
        }
        self.push_said(msg)
    }
    /// Says `msg`, built whole, and returns the cause of the type that fails there.
    /// The refusal of fn `f` as declared, said by its declaration's check.
    pub(super) fn refused_said(&self, f: FnId) -> Cause {
        Cause::Said(DiagRef {
            item: self.items.f(f).item.clone(),
            layer: Layer::Items,
            k: 0,
        })
    }
    /// `f`'s result and what it said, taken out of the body's diagnostics for the caller to
    /// keep, relabel or drop: the sink's scope (check.md 4.3).
    pub(super) fn said_in<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> (R, Vec<Msg>) {
        let n = self.sink.here();
        let r = f(self);
        let said = self.sink.take_since(n);
        (r, said)
    }
    #[track_caller]
    pub(super) fn push_said(&mut self, msg: Msg) -> Cause {
        if let Some(at) = (msg.at.as_ref()).and_then(|a| self.sink.damage_over(a)) {
            cpl_base::ev!(self.log, Check, Debug, "error.at_damage", code = msg.code.0);
            return Cause::Parse(at.clone());
        }
        cpl_base::ev!(
            self.log,
            Check,
            Debug,
            "error",
            code = msg.code.0,
            text = &msg.text
        );
        let k = self.sink.say_kth(msg);
        Cause::Said(DiagRef {
            item: self.b.item.clone(),
            layer: Layer::Body,
            k,
        })
    }
}

/// A body that has a declared result but traps when reached.
pub(super) fn trap(span: Span, ty: Ty, kind: CheckKind, msg: String) -> TExpr {
    let never = TExpr {
        kind: TK::Bool(false),
        ty: Ty::Bool,
        span,
    };
    let trap = TStmt::Assert(never, msg, span, kind, None);
    TExpr {
        kind: TK::Block(vec![trap], None),
        ty,
        span,
    }
}
