//! Other languages' single signs and words inside a statement: `!in`, `is not`, Python's
//! slices, `;`, `&&`, `then`, `step` and `new`, each read as the CP Lang it means with one
//! diagnostic.

use super::*;

impl Parser<'_> {
    /// `!in`, the C-family spelling of `not in`, at its `!`: one error, read as `not`.
    pub(in crate::parser) fn bang_not(&mut self) -> bool {
        if !self.at(T::Bang) {
            return false;
        }
        let bang = self.span();
        self.diagnostics.push(
            (msgs::foreign::BANG_NOT.error(bang, &[]))
                .with_help(habits::CMP_TOKEN.say(&[]))
                .with_fix(
                    habits::CMP_TOKEN_2.say(&[]),
                    Span::new(bang.start, self.nth_span(1).start),
                    "not ",
                ),
        );
        true
    }

    /// After `is`: Python's `x is not None` skips the `not` with one error, and the pattern
    /// after it reads as written.
    pub(in crate::parser) fn is_target(&mut self) {
        if self.at(T::Not) {
            let not = self.span();
            let is = self.prev_token().map_or(not, |t| t.span);
            self.diagnostics.push(
                (msgs::foreign::CMP_TOKEN.error(not, &[&"!=", &"is not"]))
                    .with_help(habits::CMP_TOKEN_3.say(&[&"!="]))
                    .with_fix(
                        habits::WRITE.say(&[&"!="]),
                        Span::new(is.start, not.end),
                        "!=",
                    ),
            );
            self.bump_as(T::Skipped);
        }
        self.pattern();
    }

    /// One index: an expression, or Python's slice `a:b` read as the range `a..b`, or its
    /// reversed copy `::-1` read as the whole range `..`; one error at the foreign sign.
    pub(in crate::parser) fn index_item(&mut self) {
        let at = self.checkpoint();
        if self.reversed_slice() {
            return;
        }
        if !self.at(T::Colon) {
            self.expr();
        }
        if !self.at(T::Colon) {
            return;
        }
        let colon = self.span();
        self.diagnostics.push(
            (msgs::foreign::SLICE_COLON.error(colon, &[]))
                .with_help(habits::INDEX_ITEM.say(&[]))
                .with_fix(habits::INDEX_ITEM_2.say(&[]), colon, ".."),
        );
        self.start_at(at, NodeKind::RangeExpr);
        self.bump_as(T::DotDot);
        if !matches!(self.peek(), T::RBracket | T::Comma) {
            self.expr_at(Level::BitOr);
        }
        self.finish();
    }

    fn reversed_slice(&mut self) -> bool {
        let one = self.nth(2) == T::Int && self.nth_text(2) == "1";
        if !(self.at(T::ColonColon) && self.nth(1) == T::Minus && one && self.nth(3) == T::RBracket)
        {
            return false;
        }
        let whole = Span::new(
            self.prev_token().map_or(self.span(), |t| t.span).start,
            self.nth_span(3).end,
        );
        self.diagnostics.push(
            (msgs::foreign::REVERSED_SLICE.error(self.span(), &[]))
                .with_help(habits::REVERSED_SLICE.say(&[]))
                .with_fix(habits::WRITE.say(&[&".rev"]), whole, ".rev"),
        );
        self.start(NodeKind::RangeExpr);
        self.bump_as(T::DotDot);
        self.bump_as(T::Skipped);
        self.bump_as(T::Skipped);
        self.finish();
        true
    }

    /// `;` ending a statement's line, from C: the generic error just pushed gets the habit's
    /// help and fix, and the `;` is skipped.
    pub(in crate::parser) fn statement_semi(&mut self) -> bool {
        let ends = matches!(self.nth(1), T::Newline | T::Eof | T::Dedent);
        let Some(diag) = (self.at(T::Semi) && ends)
            .then(|| self.diagnostics.pop())
            .flatten()
        else {
            return false;
        };
        let semi = self.span();
        self.diagnostics.push(
            diag.with_help(habits::STATEMENT_END_HELP.say(&[]))
                .with_fix(habits::STATEMENT_END_HELP_2.say(&[]), semi, ""),
        );
        self.bump_as(T::Skipped);
        true
    }

    /// `if c then`: another language's word where a header ends with `:`; one error, read as
    /// the `:`.
    pub(in crate::parser) fn header_word(&mut self) -> bool {
        if !(self.at(T::Ident) && habits::HEADER_WORDS.contains(&self.text())) {
            return false;
        }
        let (word, text) = (self.span(), self.text());
        self.diagnostics.push(
            (msgs::foreign::FOREIGN_THEN.error(word, &[&text]))
                .with_help(habits::FOREIGN_THEN.say(&[&text]))
                .with_fix(habits::WRITE.say(&[&":"]), word, ":"),
        );
        true
    }

    /// `0..10 step 2`: another language's word for the stride `by`; one error, read in its
    /// place.
    pub(in crate::parser) fn step_word(&mut self) -> bool {
        if !(self.at(T::Ident) && habits::STEP_WORDS.contains(&self.text())) {
            return false;
        }
        let word = self.span();
        self.diagnostics.push(
            (msgs::foreign::FOREIGN_STEP.error(word, &[]))
                .with_help(habits::FOREIGN_STEP.say(&[]))
                .with_fix(habits::WRITE.say(&[&"by"]), word, "by"),
        );
        true
    }

    /// A binary operator's token, or C's doubled `&&` / `||` read as `and` / `or` with one error.
    pub(in crate::parser) fn bump_op(&mut self) {
        let doubled = matches!(self.peek(), T::Pipe | T::Amp) && self.nth(1) == self.peek();
        if !doubled {
            return self.bump();
        }
        let span = Span::new(self.span().start, self.nth_span(1).end);
        let (foreign, ours) = if self.at(T::Amp) {
            ("&&", "and")
        } else {
            ("||", "or")
        };
        self.diagnostics.push(
            (msgs::syntax::C_LOGIC_OP.error(span, &[&foreign, &ours])).with_fix(
                habits::REPLACE_WITH.say(&[&ours]),
                span,
                ours,
            ),
        );
        self.bump_as(if ours == "and" { T::And } else { T::Or });
        self.bump_as(T::Skipped);
    }

    /// `new P(x: 1)`: another language's word before a constructor call; one error, skipped.
    pub(super) fn foreign_new(&mut self) -> bool {
        let named = self.at(T::Ident) && habits::NEW_WORDS.contains(&self.text());
        if !(named && self.nth(1) == T::Ident) {
            return false;
        }
        let (word, name) = (self.span(), self.nth_text(1));
        self.diagnostics.push(
            (msgs::foreign::FOREIGN_NEW.error(word, &[]))
                .with_help(habits::FOREIGN_NEW.say(&[&name]))
                .with_fix(
                    habits::FOREIGN_NEW_2.say(&[]),
                    Span::new(word.start, self.nth_span(1).start),
                    "",
                ),
        );
        self.bump_as(T::Skipped);
        true
    }
}
