//! Other languages' spellings, read as the CP Lang they mean (the THREE_WAY pattern): one
//! diagnostic at the construct with its habit row's help and fix (`cpl_diag::habits`), and the
//! foreign signs taken as skipped text, so the tree is the one the CP Lang spelling builds and
//! every part keeps its facts.

use super::*;
use cpl_diag::habits;

impl Parser<'_> {
    /// The significant token before the next one.
    fn prev_token(&self) -> Option<&Token> {
        (self.tokens[..self.pos].iter().rev()).find(|t| !t.kind.is_trivia())
    }

    /// `&a`, `*it` or `f(*xs)` where an operand goes: C's address-of and dereference, and
    /// Python's unpacking. The sign is skipped; the value after it is read as written.
    pub(super) fn foreign_prefix(&mut self) {
        let operand = matches!(self.nth(1), T::Ident | T::SelfKw | T::LParen | T::LBracket);
        if !(matches!(self.peek(), T::Amp | T::Star) && operand && self.glued(1)) {
            return;
        }
        let sign = self.span();
        let prev = self.prev_token().map(|t| t.kind);
        let diag = if self.at(T::Amp) {
            (msgs::foreign::C_ADDRESS.error(sign, &[]))
                .with_help(habits::C_ADDRESS.say(&[]))
                .with_fix(habits::C_ADDRESS_2.say(&[]), sign, "")
        } else if matches!(prev, Some(T::LParen | T::Comma)) {
            self.splat(sign)
        } else {
            (msgs::foreign::C_DEREF.error(sign, &[]))
                .with_help(habits::C_DEREF.say(&[]))
                .with_fix(habits::C_DEREF.say(&[]), sign, "")
        };
        self.diagnostics.push(diag);
        self.bump_as(T::Skipped);
    }

    /// `print(*a)`: Python's unpacking. The fn that prints a list's items takes the list, so
    /// there the `*` just goes; elsewhere the arguments are another language's.
    fn splat(&self, star: Span) -> Diagnostic {
        let n = self.tokens[..self.pos]
            .iter()
            .rposition(|t| !t.kind.is_trivia());
        let callee = n.and_then(|n| self.tokens[..n].iter().rev().find(|t| !t.kind.is_trivia()));
        let prints = self.prev_token().is_some_and(|t| t.kind == T::LParen)
            && callee.is_some_and(|t| t.span.text(self.src) == habits::PRINTS_ITEMS);
        let diag = msgs::foreign::PYTHON_SPLAT.error(star, &[]);
        if prints {
            (diag.with_help(habits::PYTHON_SPLAT.say(&[]))).with_fix(
                habits::C_DEREF.say(&[]),
                star,
                "",
            )
        } else {
            diag.with_help(habits::PYTHON_SPLAT_2.say(&[]))
        }
    }

    /// `(long long)n`, `(double)x`: a C cast, at its `(`. One error with the conversion call,
    /// `Int(n)` or `F64(x)`; the cast is skipped and its operand read as written.
    pub(super) fn c_cast(&mut self) -> bool {
        let to = |w: &str| {
            habits::C_CASTS
                .iter()
                .find(|(words, ..)| words.contains(&w))
        };
        let mut n = 1;
        while self.nth(n) == T::Ident && to(self.nth_text(n)).is_some() {
            n += 1;
        }
        let operand = matches!(self.nth(n + 1), T::Ident | T::Int | T::Float | T::LParen);
        if n == 1 || self.nth(n) != T::RParen || !operand || !self.glued(n + 1) {
            return false;
        }
        let picked = (1..n).filter_map(|k| to(self.nth_text(k)));
        let (_, ty, shape) =
            (picked.clone().find(|c| c.1 != habits::C_CASTS[0].1)).unwrap_or(&habits::C_CASTS[0]);
        let cast = Span::new(self.span().start, self.nth_span(n).end);
        let group = (self.nth(n + 1) == T::LParen)
            .then(|| self.nth_closes(n + 1))
            .flatten();
        let group_end = group.map(|c| self.nth_span(c).end);
        for _ in 0..=n {
            self.bump_as(T::Skipped);
        }
        self.postfix();
        let end = self.prev_token().map_or(cast.end, |t| t.span.end);
        let whole = group_end == Some(end);
        let mut diag = msgs::foreign::C_CAST
            .error(cast, &[])
            .with_help(shape.say(&[]));
        let edits = if whole {
            vec![(cast, ty.to_string())]
        } else {
            vec![
                (cast, format!("{ty}(")),
                (Span::point(end), ")".to_string()),
            ]
        };
        diag.fixes.push(cpl_diag::Fix {
            title: habits::C_CAST.say(&[ty]),
            edits,
        });
        self.diagnostics.push(diag);
        true
    }

    /// `auto x = 0`, `int x = 0` or `auto (a, b) = ..`: a C++ type word where `let` goes.
    pub(super) fn c_auto_ahead(&self) -> bool {
        let named = self.nth(1) == T::Ident && matches!(self.nth(2), T::Eq | T::Colon);
        let unpacked = matches!(self.nth(1), T::LParen | T::LBracket)
            && self.nth_closes(1).is_some_and(|c| self.nth(c + 1) == T::Eq);
        habits::C_DECL_WORDS.contains(&self.text()) && (named || unpacked)
    }

    /// The keyword a `let` statement is read with: C++'s `auto x = 0` (`c_auto`) is the `var` a
    /// C++ variable is.
    pub(super) fn let_keyword(&self) -> TokenKind {
        if self.at(T::Ident) {
            T::Var
        } else {
            self.peek()
        }
    }

    /// `let mut`, the foreign spelling of `var`: said once, and read as the `var` it means.
    pub(super) fn let_mut(&mut self, let_at: Span) {
        if self.at(T::Mut) {
            let both = Span::new(let_at.start, self.span().end);
            let err = msgs::stmt::LET_MUT.error(both, &[]);
            self.diagnostics
                .push(err.with_fix("write `var`", both, "var"));
            self.bump();
        }
    }

    /// The one error for C++'s `auto x = 0`, then the statement it begins.
    pub(super) fn c_auto(&mut self) {
        let at = self.checkpoint();
        let kw = self.span();
        self.diagnostics.push(
            (msgs::foreign::LET_KEYWORD.error(kw, &[&self.text()]))
                .with_help(habits::C_AUTO.say(&[]))
                .with_fix(habits::WRITE.say(&[&"let"]), kw, "let"),
        );
        self.let_stmt(at);
    }
}
