//! `debug(x)` and `debug(a, b)`: the checker hands the `debug` role fns the line and source text
//! of their values (Rtrace.4).

use super::call::CallArg;
use super::*;

impl Infer<'_> {
    /// Whether `n` names the fns filling the `debug` roles here (Rtrace.4).
    pub(crate) fn names_debug(&self, n: &str) -> bool {
        let d = [Role::Debug, Role::DebugAll].map(|r| self.rows.role_fn(r));
        matches!(self.named(self.b.module, n), Some(Named::Fn(f)) if d.contains(&Some(f)))
    }
    /// `debug(x)`'s and `debug(a, b)`'s `label:`: the line and the source text of each value,
    /// unless the call names its own (Rtrace.4).
    pub(crate) fn debug_args(&mut self, args: &[CallArg], span: Span) -> Vec<CallArg> {
        let mut out = args.to_vec();
        // Preserve the original named spelling for an explicit source label.
        for arg in &mut out {
            if arg.label.as_deref() == Some("src") && arg.written().is_some() {
                arg.label = Some("label".into());
            }
        }
        if args.is_empty() || out.iter().any(|a| a.label.as_deref() == Some("label")) {
            return out;
        }
        let values: Vec<String> = args.iter().map(|a| self.text(a.value_at())).collect();
        let label = format!("[line {}] {}", self.line_at(span), values.join(", "));
        let v = self.text_value(label, span);
        out.push(CallArg::held(Some("label".into()), v, span));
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
