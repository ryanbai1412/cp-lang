//! An optional given where its value is needed: said at the argument as a value that may be
//! None, with the edits that settle it (handbook/design/ux/editor-diagnostics.md, D3).

use super::origin::Origin;
use super::*;

enum Fallback {
    Bare,
    Argument,
    Grouped,
    Omit,
}

pub(super) struct Given {
    site: SourceId,
    arg: Span,
    ty: Ty,
}

impl Infer<'_> {
    /// Remember the argument as read by the call, before coercion to its parameter.
    pub(super) fn given(&mut self, x: &next::Expr, ty: &Ty, at: Span) {
        if self.optional_of(ty).is_none() {
            return;
        }
        if let Some(call) = x
            .syntax()
            .ancestors()
            .skip(1)
            .find_map(next::CallExpr::cast)
        {
            self.handed(ty, at, self.at(&call));
        }
    }

    /// The value `x` written in a string's hole, remembered when it is an optional.
    pub(super) fn piece(&mut self, x: &next::Expr) -> TExpr {
        let v = self.expr(x, None);
        if self.optional_of(&v.ty).is_some() {
            self.handed(&v.ty, v.span, v.span);
        }
        v
    }

    /// An optional handed on at `arg`, whose bound is checked at `site`.
    fn handed(&mut self, t: &Ty, arg: Span, site: Span) {
        self.b.close.given.push(Given {
            site: self.b.item.at(site),
            arg,
            ty: t.clone(),
        });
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
        if unmet.0 == &Ty::Bool
            && matches!(why, Origin::Stated(f, _) if self.rows.role_fn(Role::TokenInput) == Some(f))
        {
            let text = cpl_diag::msgs::check::NOT_A_TOKEN_TYPE_READ_CAN_T_READ.say(&[]);
            let msg = Msg::verdict(cpl_diag::codes::NOT_A_TOKEN_TYPE, text);
            let help = "read the token as a string and compare it, e.g. `read<Str>() == \"YES\"`";
            return self.say_stated(span, msg, Some(help.into()), None);
        }
        let mut at = span.clone();
        // A string's hole is the reader's; the std fn that fills it is not theirs to read.
        let mut stated = match self.hole(why) {
            true => Some("a string's hole takes a value that prints, one with `Show`".into()),
            false => stated,
        };
        if let Some((there, how)) = self.maybe_none(unmet.0, unmet.1, &span, why, &mut msg) {
            (at, help) = (there, how);
            stated = stated.filter(|_| !self.hole(why));
        } else if unmet.0 == &Ty::Bool
            && self.rows.role_trait(Role::DeriveFields) == Some(unmet.1.tr)
        {
            help = self.bool_output_help(why).or(help);
        } else if help.is_none() {
            help = self.range_add_help(unmet.0, unmet.1, stated.is_some());
        }
        self.say_stated(at, msg, help, stated)
    }

    /// The output call chooses how to show the answer (R10.3.3).
    fn bool_output_help(&self, why: Origin) -> Option<String> {
        let Origin::Stated(f, _) = why else {
            return None;
        };
        let example = if self.hole(why) {
            "{yes(b)}"
        } else if self.rows.role_fn(Role::Print) == Some(f) {
            "print(yes(b))"
        } else if self.rows.role_fn(Role::Write) == Some(f) {
            "write(yes(b))"
        } else {
            return None;
        };
        Some(format!(
            "for a Boolean `b`, use `{example}` to output the answer word"
        ))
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
        // Unwrapping cannot fix a mismatch with the trait argument, e.g. `?Int + Str`.
        if !r.args.is_empty() && !self.impls().holds(&inner, r) {
            msg.text = format!("`{shown}` does not implement `{}`", self.show_trait(r));
            return None;
        }
        let tr = self.items.t(r.tr).name.clone();
        msg.text = format!("`{shown}` may be None, and `{tr}` needs the `{was}` inside");
        let help =
            "give it a value first: `x ?? d` is `d` when `x` is None, and `x!` says it never is";
        // Only this call's own argument can settle its bound, not an argument of a nested call.
        let mut given = self.b.close.given.iter().filter(|g| g.site == *span);
        let (Some(g), None) = (given.next(), given.next()) else {
            return Some((span.clone(), Some(help.into())));
        };
        if self.zonk(&g.ty) != self.zonk(root) {
            return Some((span.clone(), Some(help.into())));
        }
        let arg = g.arg;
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
        let Some(expr) = self.written_expr(arg) else {
            return;
        };
        let x = self.text(arg);
        let (start, end) = (Span::new(arg.start, arg.start), Span::new(arg.end, arg.end));
        let (start, end) = (self.b.item.at(start), self.b.item.at(end));
        // Postfix `!` must bind to all of `x+1`, however the author spaced it.
        let (left, right) = if matches!(
            expr,
            next::Expr::Name(_)
                | next::Expr::Call(_)
                | next::Expr::Field(_)
                | next::Expr::Index(_)
                | next::Expr::Paren(_)
                | next::Expr::Unwrap(_)
        ) {
            ("", "")
        } else {
            ("(", ")")
        };
        let mut fix = |told: &str, suffix: &str, grouped: bool| {
            let (before, after) = if grouped { ("(", ")") } else { ("", "") };
            let open = format!("{before}{left}");
            let close = format!("{right}{suffix}{after}");
            let code = format!("{open}{x}{close}");
            let mut edits = vec![(end.clone(), close)];
            if !open.is_empty() {
                edits.insert(0, (start.clone(), open));
            }
            msg.fixes
                .push(cpl_base::msg::Fix::write(&code, Some(told), edits));
        };
        // `xs[i]` also checks a parameter. Only an argument written as one is a value slot.
        let offer = match fallback {
            Fallback::Argument => expr.syntax().parent().and_then(next::Arg::cast).is_some(),
            Fallback::Bare | Fallback::Grouped => true,
            Fallback::Omit => false,
        };
        if self.shallow_ref(inner) == &Ty::Int && offer {
            fix(
                "-1 when it is None",
                " ?? -1",
                matches!(fallback, Fallback::Grouped),
            );
        }
        fix("it is never None, and traps if it is", "!", false);
    }

    fn written_expr(&self, at: Span) -> Option<next::Expr> {
        let item = self.bodies.item(&self.b.item)?;
        let mut node = item.syntax().clone();
        loop {
            if node.span() == at {
                if let Some(expr) = next::Expr::cast(node.clone()) {
                    return Some(expr);
                }
            }
            let child = node
                .children()
                .find(|n| n.span().start <= at.start && at.end <= n.span().end)?;
            node = child;
        }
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
            let fallback = if matches!(why, Why::Written(_) | Why::Ret(_) | Why::Place(_)) {
                Fallback::Bare
            } else if matches!(why, Why::Param(..)) {
                Fallback::Argument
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
