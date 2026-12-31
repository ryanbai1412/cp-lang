//! `debug(x)`: the checker hands the `debug` role fn the line and source text of `x`
//! (Rtrace.4).

use super::call::CallArg;
use super::*;

impl Infer<'_> {
    /// Whether `n` names the fn filling the `debug` role here (Rtrace.4).
    pub(crate) fn names_debug(&self, n: &str) -> bool {
        let d = self.rows.role_fn(Role::Debug);
        matches!(self.named(self.b.module, n), Some(Named::Fn(f)) if d == Some(f))
    }
    /// `debug(x)`'s `src:`: its line and the source text of `x` (Rtrace.4).
    pub(crate) fn debug_args(&mut self, args: &[CallArg], span: Span) -> Vec<CallArg> {
        let mut out = args.to_vec();
        if let [x] = args {
            let src = format!("[line {}] {}", self.line_at(span), self.text(x.value_at()));
            let v = self.text_value(src, span);
            out.push(CallArg::held(Some("src".into()), v, span));
        }
        out
    }
    /// The 1-based line of its file `span` starts on.
    pub(crate) fn line_at(&self, span: Span) -> usize {
        let at = self.b.item.at(span);
        let t = self.bodies.source(&at);
        let start = t.span(&at).start as usize;
        t.text.get(..start).map_or(0, |s| s.matches('\n').count()) + 1
    }
}
