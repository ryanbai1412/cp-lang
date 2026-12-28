//! `let (a, b) = v` and `let {x, y} = v` on a value they cannot open: said once (R02.5.5).

use super::*;
use cpl_base::unbuilt::Unbuilt;

impl Infer<'_> {
    /// Tuple or record pattern `p` of `n` parts, which cannot open a `t`: said once, by the
    /// callee's own help when it has one. Only a struct has fields to open, so `let (u, v) =
    /// U(1)` is a mismatch; a type still unknown is unbuilt, and one holding the error was said.
    pub(crate) fn cannot_open(
        &mut self,
        p: &next::Pattern,
        n: usize,
        callee: Option<(FnId, u32)>,
        t: &Ty,
        span: Span,
    ) -> Cause {
        if !matches!(self.shallow(t), Ty::Struct(..)) {
            if self.mentions_error(t) {
                return self.error_of(t, span);
            }
            if self.unknown(t) {
                return self.fail(span, Unbuilt::LetPattern);
            }
        }
        if let Some(said) = callee.and_then(|(f, end)| self.destructure_said(f, n, t, span, end)) {
            return said;
        }
        let what = match matches!(p, next::Pattern::Record(_)) {
            true => "a record pattern".to_string(),
            false => format!("a tuple pattern of {n}"),
        };
        self.mismatch(span, &what, t)
    }
    /// A tuple pattern of `n` at `at` that can't open `t`, what `callee` gives (its call ends
    /// at `end`): `callee`'s `@on_destructure` says why, with its fix (R02.5.5). What it said.
    pub(crate) fn destructure_said(
        &mut self,
        callee: FnId,
        n: usize,
        t: &Ty,
        at: Span,
        end: u32,
    ) -> Option<Cause> {
        let said = self.items.f(callee).on_destructure.clone()?;
        let opens = match self.field_tys(t) {
            Some((s, _)) => self.items.s(s).record || self.shapes.tuple(n) == Some(s),
            None => true,
        };
        if opens || self.mentions_error(t) {
            return None;
        }
        let text = (said.help.unwrap_or_default()).replace("{n}", &n.to_string());
        let code = said.code.unwrap_or(cpl_diag::codes::TYPE_MISMATCH);
        let mut msg = Msg::verdict(code, text);
        if let Some(fix) = said.fix {
            let write = cpl_diag::habits::WRITE.say(&[&fix]);
            msg.help = Some(write.clone());
            msg.fixes.push(cpl_base::msg::Fix {
                title: write,
                edits: vec![(self.b.item.at(Span::new(end, end)), fix)],
            });
        }
        Some(self.fail(at, msg))
    }
}
