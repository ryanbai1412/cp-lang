//! How a check reports: its errors, and its decisions as `log` events
//! (plan/next/design/signals.md 4.2).
use super::*;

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
        let origin = &self.b.tys[x].origin;
        cpl_base::ev!(
            log,
            Check,
            Debug,
            what,
            var = x,
            kind = format!("{:?}", origin.kind),
            at = origin.at.span.start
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
        self.err_help(span, msg, None);
    }
    #[track_caller]
    pub(super) fn err_help(&mut self, span: Span, msg: impl Into<Msg>, help: Option<String>) {
        self.err_help_at(self.b.item.at(span), msg, help);
    }
    #[track_caller]
    pub(super) fn err_help_at(&mut self, at: SourceId, msg: impl Into<Msg>, help: Option<String>) {
        let mut msg = Msg::at(at, msg);
        if help.is_some() {
            msg.help = help;
        }
        cpl_base::ev!(
            self.log,
            Check,
            Debug,
            "error",
            code = msg.code.0,
            text = &msg.text
        );
        self.errors.push(msg);
    }
}
