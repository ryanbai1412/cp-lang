//! An optional given where its value is needed: said at the argument as a value that may be
//! None, with the edits that settle it (handbook/design/ux/editor-diagnostics.md, D3).

use super::origin::Origin;
use super::*;

impl Infer<'_> {
    /// A call's argument `x` checked against `want`, remembered when it is an optional.
    pub(super) fn given(&mut self, x: &next::Expr, want: Want<'_>, at: Span) -> TExpr {
        let v = self.expr_for(x, Some(want));
        if self.optional_of(&v.ty).is_some() {
            self.b.close.given.push((self.b.item.at(at), v.ty.clone()));
        }
        v
    }
    /// Says `msg`, that `unmet.0` misses the trait `unmet.1` asks at `span`, with its help and
    /// the bound as stated; reworded first when only an answer for None is missing.
    pub(super) fn say_unmet(
        &mut self,
        unmet: (&Ty, &decls::TraitRef),
        span: SourceId,
        why: Origin,
        mut msg: Msg,
        (mut help, stated): (Option<String>, Option<String>),
    ) -> Cause {
        let mut at = span.clone();
        if let Some((there, how)) = self.maybe_none(unmet.0, unmet.1, &span, why, &mut msg) {
            (at, help) = (there, how);
        }
        self.say_stated(at, msg, help, stated)
    }
    /// `msg` reworded when `root`, which misses `r` at `span`, is an optional of a type that
    /// has it: only an answer for None is missing, the reader's to give. Gives where to say it
    /// and its help: at the one argument that is the optional, with its fixes, when there is one.
    fn maybe_none(
        &mut self,
        root: &Ty,
        r: &decls::TraitRef,
        span: &SourceId,
        why: Origin,
        msg: &mut Msg,
    ) -> Option<(SourceId, Option<String>)> {
        let inner = (self.optional_of(root)).filter(|i| self.has_impl(i, r.tr))?;
        let (shown, was) = (self.show(root), self.show(&inner));
        let tr = self.items.t(r.tr).name.clone();
        msg.text = format!("`{shown}` may be None, and `{tr}` needs the `{was}` inside");
        let help =
            "give it a value first: `x ?? d` is `d` when `x` is None, and `x!` says it never is";
        // The outermost optional argument: `print(f(m))` is `f(m)`'s to settle, not `m`'s.
        let within = |a: &Span, b: &Span| b.start <= a.start && a.end <= b.end;
        let here: Vec<Span> = (self.b.close.given.iter())
            .filter(|(a, _)| a.item == span.item && within(&a.span, &span.span))
            .map(|(a, _)| a.span)
            .collect();
        let mut given = (here.iter()).filter(|a| !here.iter().any(|b| a != &b && within(a, b)));
        let (Some(&arg), None) = (given.next(), given.next()) else {
            return Some((span.clone(), Some(help.into())));
        };
        let x = self.text(arg);
        let asks = if let Origin::Stated(f, _) = why {
            self.items.f(f).name.clone()
        } else {
            tr
        };
        msg.text =
            format!("`{x}` may be None: it is a `{shown}`, and `{asks}` needs the `{was}` inside");
        let (start, end) = (Span::new(arg.start, arg.start), Span::new(arg.end, arg.end));
        let (start, end) = (self.b.item.at(start), self.b.item.at(end));
        // An operand written with spaces outside brackets may bind looser than `??`.
        let wrap = loose(&x);
        let x = if wrap { format!("({x})") } else { x };
        let mut fix = |title: String, tail: &str| {
            let mut edits = vec![(end.clone(), tail.to_string())];
            if wrap {
                edits = vec![
                    (start.clone(), "(".into()),
                    (end.clone(), format!("){tail}")),
                ];
            }
            msg.fixes.push(cpl_base::msg::Fix { title, edits });
        };
        if self.shallow_ref(&inner) == &Ty::Int {
            fix(format!("write `{x} ?? -1`: -1 when it is None"), " ?? -1");
        }
        fix(
            format!("write `{x}!`: it is never None, and traps if it is"),
            "!",
        );
        Some((self.b.item.at(arg), None))
    }
}

/// Whether `text` has a space outside every bracket and string, so an operator after it could
/// bind to its last part alone.
fn loose(text: &str) -> bool {
    let (mut depth, mut quoted) = (0usize, false);
    text.chars().any(|c| {
        quoted ^= c == '"';
        if !quoted && matches!(c, '(' | '[' | '{') {
            depth += 1;
        } else if !quoted && matches!(c, ')' | ']' | '}') {
            depth = depth.saturating_sub(1);
        }
        c == ' ' && depth == 0 && !quoted
    })
}
