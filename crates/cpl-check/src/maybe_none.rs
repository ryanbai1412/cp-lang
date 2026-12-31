//! An optional given where its value is needed: said at the argument as a value that may be
//! None, with the edits that settle it (handbook/design/ux/editor-diagnostics.md, D3).

use super::origin::Origin;
use super::*;

enum Fallback {
    Bare,
    Grouped,
    Omit,
}

impl Infer<'_> {
    /// A call's argument `x` checked against `want`, remembered when it is an optional.
    pub(super) fn given(&mut self, x: &next::Expr, want: Want<'_>, at: Span) -> TExpr {
        let v = self.expr_for(x, Some(want));
        self.handed(&v.ty, at);
        v
    }

    /// The value `x` written in a string's hole, remembered when it is an optional.
    pub(super) fn piece(&mut self, x: &next::Expr) -> TExpr {
        let v = self.expr(x, None);
        self.handed(&v.ty, v.span);
        v
    }

    /// Remembers a value of type `t` handed on at `at`, when it is an optional.
    fn handed(&mut self, t: &Ty, at: Span) {
        if self.optional_of(t).is_some() {
            self.b.close.given.push((self.b.item.at(at), t.clone()));
        }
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
        // A string's hole is the reader's; the std fn that fills it is not theirs to read.
        let mut stated = match self.hole(why) {
            true => Some("a string's hole takes a value that prints, one with `Show`".into()),
            false => stated,
        };
        if let Some((there, how)) = self.maybe_none(unmet.0, unmet.1, &span, why, &mut msg) {
            (at, help) = (there, how);
            stated = stated.filter(|_| !self.hole(why));
        }
        self.say_stated(at, msg, help, stated)
    }

    /// Whether `why` is a string's hole, filled through the `@role(interpolation)` fn.
    fn hole(&self, why: Origin) -> bool {
        matches!(why, Origin::Stated(f, _) if self.rows.role_fn(Role::Interpolation) == Some(f))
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
        // An entry reads as its value (R07.9.9): a search's `?Entry<K, Int>` is said, and
        // settled, as the `?Int` it gives.
        let x = self.text(arg);
        let entry = matches!(self.shallow_ref(&inner), Ty::Struct(..));
        let int = entry && self.reads(&inner, &Ty::Int, arg, super::why::Why::Checked);
        let (inner, shown, was) = match int {
            true => (Ty::Int, "?Int".to_string(), "Int".to_string()),
            false => (inner, shown, was),
        };
        let asks = if self.hole(why) {
            "the string".to_string()
        } else if let Origin::Stated(f, _) = why {
            format!("`{}`", self.items.f(f).name)
        } else {
            format!("`{tr}`")
        };
        msg.text =
            format!("`{x}` may be None: it is a `{shown}`, and {asks} needs the `{was}` inside");
        self.settles(arg, &inner, Fallback::Bare, msg);
        Some((self.b.item.at(arg), None))
    }
}

impl Infer<'_> {
    /// Onto `msg`, the edits that settle the optional written at `arg`, holding an `inner`:
    /// a default only where one is conventional, and `!` for a value known to be there.
    fn settles(&mut self, arg: Span, inner: &Ty, fallback: Fallback, msg: &mut Msg) {
        let x = self.text(arg);
        let (start, end) = (Span::new(arg.start, arg.start), Span::new(arg.end, arg.end));
        let (start, end) = (self.b.item.at(start), self.b.item.at(end));
        // An optional written with spaces outside brackets may bind looser than `??` or `!`.
        let x = if loose(&x) { format!("({x})") } else { x };
        let mut fix = |told: &str, new: String| {
            // The edit keeps the text and writes around it: what `new` has before and after.
            let (open, close) = new.split_once(&self.text(arg)).unwrap_or(("", &new));
            let mut edits = vec![(end.clone(), close.to_string())];
            if !open.is_empty() {
                edits.insert(0, (start.clone(), open.to_string()));
            }
            let title = format!("write `{new}`: {told}");
            msg.fixes.push(cpl_base::msg::Fix { title, edits });
        };
        if self.shallow_ref(inner) == &Ty::Int && !matches!(fallback, Fallback::Omit) {
            let or = format!("{x} ?? -1");
            let or = if matches!(fallback, Fallback::Grouped) {
                format!("({or})")
            } else {
                or
            };
            fix("-1 when it is None", or);
        }
        fix("it is never None, and traps if it is", format!("{x}!"));
    }

    /// `msg`, that `e` is no `want`, the type asked of it for `why`, with where that was
    /// asked; reworded, with its fixes, when `e` is an optional of what fits `want`.
    pub(super) fn none_for(&mut self, e: &TExpr, want: &Ty, why: super::why::Why, msg: Msg) -> Msg {
        let mut msg = self.why_said(why, e.span, want, msg);
        // Fits as `e!` would: an entry reads as its value (R07.9.9), so `?Entry<K, T>` is
        // said as the `?T` it gives here.
        if (self.optional_of(&e.ty)).is_some_and(|i| self.reads(&i, want, e.span, why)) {
            let (x, was) = (self.text(e.span), self.show(want));
            msg.text = format!(
                "`{x}` may be None: it is a `?{was}`, and here the `{was}` inside is needed"
            );
            // A method argument can be a key in `xs[i]`: -1 is never a valid index.
            let value = matches!(why, Why::Written(_) | Why::Ret(_) | Why::Place(_))
                || matches!(why, Why::Param(f, _) if self.items.f(f).self_ty.is_none());
            let fallback = if value {
                Fallback::Bare
            } else {
                Fallback::Omit
            };
            self.settles(e.span, want, fallback, &mut msg);
        }
        msg
    }

    /// Whether a value of type `have` at `at` is taken where `want` is asked for `why`.
    fn reads(&mut self, have: &Ty, want: &Ty, at: Span, why: super::why::Why) -> bool {
        let held = TExpr {
            kind: TK::Error,
            ty: have.clone(),
            span: at,
        };
        let (_, t) = self.trial(|cx| cx.coerce(held, want, why));
        let said = self.sink.said_since(t.mark.said);
        self.discard(t);
        !said
    }

    /// `msg` reworded, with its fixes, for an ordering whose side `e` alone is an optional.
    pub(super) fn none_ordered(&mut self, e: &TExpr, op: &dyn std::fmt::Display, msg: &mut Msg) {
        let Some(inner) = self.optional_of(&e.ty) else {
            return;
        };
        let (x, shown) = (self.text(e.span), self.show(&e.ty));
        msg.text = format!("`{x}` may be None: it is a `{shown}`, and `{op}` cannot order None");
        self.settles(e.span, &inner, Fallback::Grouped, msg);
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
