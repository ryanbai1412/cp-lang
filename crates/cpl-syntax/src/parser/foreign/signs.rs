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
                    .with_replacement(Span::new(is.start, not.end), "!="),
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
                .with_replacement(whole, ".rev"),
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
                .with_replacement(word, ":"),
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
                .with_replacement(word, "by"),
        );
        true
    }

    /// Operators from other languages in infix position. Keep the original text for recovery.
    pub(in crate::parser) fn foreign_binary(&self) -> Option<ops::Binary> {
        // Recover only between operands. `xor` remains a name in calls and declarations.
        if self.at(T::Ident)
            && self.text() == "xor"
            && crate::parser::expr::begins_operand(self.nth(1))
        {
            return ops::binary(T::Caret);
        }
        // `a || b` and `a && b` are C's `or` and `and`: read so, with one error (`bump_op`).
        if matches!(self.peek(), T::Pipe | T::Amp) && self.nth(1) == self.peek() && self.glued(1) {
            return ops::binary(if self.at(T::Amp) { T::And } else { T::Or });
        }
        None
    }

    /// Consume a binary operator and diagnose foreign spellings once.
    pub(in crate::parser) fn bump_op(&mut self) {
        if self.at(T::Ident) && self.text() == "xor" {
            self.diagnostics
                .push(msgs::foreign::INFIX_XOR.error(self.span(), &[]));
            return self.bump_as(T::Caret);
        }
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

    /// `for a, b in xs`: a tuple pattern with no parentheses, read as the tuple it means with one
    /// error that adds them.
    pub(in crate::parser) fn bare_tuple_pattern(&mut self) {
        let (at, start) = (self.checkpoint(), self.span().start);
        self.pattern();
        if !(self.at(T::Comma) && self.on_line_ahead(T::In)) {
            return;
        }
        self.start_at(at, NodeKind::TuplePat);
        while self.eat(T::Comma) {
            self.pattern();
        }
        self.finish();
        let tuple = Span::new(
            start,
            self.prev_token().map_or(start, |t| t.span.end).max(start),
        );
        let ours = format!("({})", self.src_text(tuple.start, tuple.end));
        self.diagnostics.push(
            (msgs::foreign::BARE_TUPLE_PATTERN.error(tuple, &[])).with_fix(
                habits::BARE_TUPLE_PATTERN_2.say(&[]),
                tuple,
                &ours,
            ),
        );
    }

    /// `a, b = b, a` as a statement: the names before `=` read as the tuple they mean, with one
    /// error whose fix adds the parentheses on both sides: the error's index goes to
    /// `bare_tuple_rhs`, which adds the value side's.
    pub(in crate::parser) fn bare_tuple_lhs(
        &mut self,
        at: Checkpoint,
        stmt: bool,
    ) -> Option<usize> {
        if !(stmt && self.at(T::Comma) && self.on_line_ahead(T::Eq)) {
            return None;
        }
        let tuple = self.bare_tuple_expr(at, |k| matches!(k, T::Newline | T::Indent | T::Dedent));
        let index = self.diagnostics.len();
        self.diagnostics.push(
            (msgs::foreign::BARE_TUPLE_PATTERN.error(tuple, &[]))
                .with_help(habits::TUPLE_ASSIGN_2.say(&[]))
                .with_edits(
                    habits::BARE_TUPLE_PATTERN_2.say(&[]),
                    vec![
                        (Span::point(tuple.start), "(".into()),
                        (Span::point(tuple.end), ")".into()),
                    ],
                ),
        );
        Some(index)
    }

    /// The value side of `a, b = b, a`, after a bare tuple before the `=`: its parentheses join
    /// the fix.
    pub(in crate::parser) fn bare_tuple_rhs(&mut self, at: Checkpoint, lhs: Option<usize>) {
        let Some(lhs) = lhs.filter(|_| self.at(T::Comma)) else {
            return;
        };
        let tuple = self.bare_tuple_expr(at, |k| matches!(k, T::Eq | T::OpEq));
        if let Some(fix) = self.diagnostics[lhs].fixes.first_mut() {
            fix.edits.push((Span::point(tuple.start), "(".into()));
            fix.edits.push((Span::point(tuple.end), ")".into()));
        }
    }

    /// Wraps the expression at `at` and the ones after its commas in a `TupleExpr`; the span runs
    /// from the first significant token after the last `stop` token.
    fn bare_tuple_expr(&mut self, at: Checkpoint, stop: fn(TokenKind) -> bool) -> Span {
        let start = (self.tokens[..self.pos].iter().rev())
            .take_while(|t| !stop(t.kind))
            .filter(|t| !t.kind.is_trivia())
            .last()
            .map_or(self.span().start, |t| t.span.start);
        self.start_at(at, NodeKind::TupleExpr);
        while self.eat(T::Comma) {
            self.expr();
        }
        self.finish();
        Span::new(
            start,
            self.prev_token().map_or(start, |t| t.span.end).max(start),
        )
    }

    /// `case 1:`, C's arm: the word skipped and the `:` read as `=>`, one error that fixes both.
    pub(in crate::parser) fn case_pattern(&mut self) {
        let named = self.at(T::Ident) && habits::CASE_WORDS.contains(&self.text());
        if !(named && !matches!(self.nth(1), T::FatArrow | T::Colon | T::If | T::Newline)) {
            return self.pattern();
        }
        let (word, text) = (self.span(), self.text());
        self.bump_as(T::Skipped);
        let from = self.span().start;
        self.pattern();
        let pattern = self.src_text(from, self.span().start.max(from));
        let mut edits = vec![(Span::new(word.start, from), String::new())];
        if self.at(T::Colon) {
            edits.push((self.span(), " =>".into()));
        }
        self.diagnostics.push(
            (msgs::foreign::C_CASE.error(word, &[&text]))
                .with_help(habits::C_CASE.say(&[&pattern]))
                .with_write(&format!("{pattern} =>"), edits),
        );
    }

    /// `p: body`, an arm with `:` (decision 4.1), and its body: one error whose fix writes `=>`,
    /// and the body kept as a block. After `case`, whose error already fixes the `:`, the `:` over
    /// an indented body reads as the `=>` it means, so the body is the arm's.
    pub(in crate::parser) fn colon_arm(&mut self) {
        let colon = self.span();
        let covered = |d: &Diagnostic| {
            (d.fixes.first()).is_some_and(|f| f.edits.iter().any(|e| e.0 == colon))
        };
        if !self.diagnostics.last().is_some_and(covered) {
            self.diagnostics
                .push((msgs::syntax::COLON_ARM.error(colon, &[])).with_fix(
                    habits::REPLACE_WITH.say(&[&"=>"]),
                    colon,
                    " =>",
                ));
        } else if self.nth(1) == T::Newline && self.nth(2) == T::Indent {
            self.bump_as(T::FatArrow);
            return self.arm_body();
        }
        self.block();
    }

    /// `let [a, b] = xs`: a list unpacked; one error, read as a tuple pattern so the names bind.
    pub(in crate::parser) fn list_pattern(&mut self) {
        self.diagnostics.push(
            (msgs::foreign::LIST_PATTERN.error(self.span(), &[]))
                .with_help(habits::LIST_PATTERN.say(&[])),
        );
        self.list(NodeKind::TuplePat, T::RBracket, "the list pattern", |p| {
            p.pattern()
        });
    }

    /// `greater<>()`: C++'s empty type arguments before a call. CP Lang infers them, so the `<>`
    /// is skipped and the call reads as written without it.
    pub(in crate::parser) fn empty_type_args(&mut self) -> bool {
        if self.nth(1) != T::Gt {
            return false;
        }
        let span = Span::new(self.span().start, self.nth_span(1).end);
        self.diagnostics.push(
            (msgs::foreign::EMPTY_TYPE_ARGS.error(span, &[]))
                .with_help(habits::EMPTY_TYPE_ARGS.say(&[]))
                .with_fix(habits::EMPTY_TYPE_ARGS_2.say(&[]), span, ""),
        );
        self.bump_as(T::Skipped);
        self.bump_as(T::Skipped);
        true
    }

    /// `List[Int]`: Python's type arguments in brackets right after a type's name, read as the
    /// `<Int>` they mean.
    pub(in crate::parser) fn bracket_type_args(&mut self) -> bool {
        let open = self.span();
        if !(self.at(T::LBracket) && self.prev_token().is_some_and(|t| t.span.end == open.start)) {
            return false;
        }
        self.start(NodeKind::GenericArgs);
        self.bump_as(T::Lt);
        loop {
            self.targ();
            if !self.eat(T::Comma) || self.at(T::RBracket) {
                break;
            }
        }
        let close = self.span();
        let inner = self.src_text(open.end, close.start.max(open.end));
        let mut edits = vec![(open, "<".to_string())];
        if self.at(T::RBracket) {
            edits.push((close, ">".into()));
            self.bump_as(T::Gt);
        }
        self.finish();
        self.diagnostics.push(
            (msgs::foreign::BRACKET_TYPE_ARGS.error(open, &[]))
                .with_help(habits::BRACKET_TYPE_ARGS.say(&[]))
                .with_write(&format!("<{inner}>"), edits),
        );
        true
    }

    /// `Int?`: Swift's and Kotlin's optional type, read as the `?Int` it means.
    pub(in crate::parser) fn postfix_optional(&mut self, at: Checkpoint, start: u32) {
        let mark = self.span();
        if !(self.at(T::Question) && self.prev_token().is_some_and(|t| t.span.end == mark.start)) {
            return;
        }
        self.start_at(at, NodeKind::OptionalType);
        self.bump_as(T::Skipped);
        self.finish();
        self.diagnostics.push(
            (msgs::foreign::POSTFIX_OPTIONAL.error(mark, &[]))
                .with_help(habits::POSTFIX_OPTIONAL.say(&[]))
                .with_edits(
                    habits::POSTFIX_OPTIONAL_2.say(&[]),
                    vec![(Span::point(start), "?".into()), (mark, String::new())],
                ),
        );
    }

    /// `fn f(x: Int): Int = ..`: a result type after `:`, as in Python's and Kotlin's
    /// signatures, read as the `-> Int` it means. A capitalized name, then what can follow a
    /// type (`=`, `:`, `<`, `?`), tells it from the `:` that opens the body.
    pub(in crate::parser) fn colon_return_type(&mut self) {
        let typed = self.nth(1) == T::Ident
            && self.src[self.nth_span(1).start as usize..].starts_with(char::is_uppercase)
            && matches!(self.nth(2), T::Eq | T::Colon | T::Lt | T::Question);
        if !(self.at(T::Colon) && typed) {
            return;
        }
        let colon = self.span();
        let before = self.prev_token().map_or(colon.start, |t| t.span.end);
        self.start(NodeKind::RetType);
        self.bump_as(T::Arrow);
        let from = self.span().start;
        self.ty();
        self.finish();
        let ty = self.src_text(from, self.span().start.max(from));
        self.diagnostics.push(
            (msgs::foreign::COLON_RETURN_TYPE.error(colon, &[]))
                .with_help(habits::COLON_RETURN_TYPE.say(&[&ty]))
                .with_fix(
                    habits::REPLACE_WITH.say(&[&"->"]),
                    Span::new(before, colon.end),
                    " ->",
                ),
        );
    }

    /// `Point { x: 1, y: 2 }`: Rust's and C's struct literal, read as the call
    /// `Point(x: 1, y: 2)` it means.
    pub(in crate::parser) fn struct_literal(&mut self, at: Checkpoint, wraps: &mut u32) -> bool {
        let upper = |t: &Token| self.src[t.span.start as usize..].starts_with(char::is_uppercase);
        let named = self
            .prev_token()
            .is_some_and(|t| t.kind == T::Ident && upper(t));
        if !(named && self.nth(1) == T::Ident && self.nth(2) == T::Colon) {
            return false;
        }
        let (before, open) = (self.prev_token().map_or(0, |t| t.span.end), self.span());
        if self.wrap_at(at, NodeKind::CallExpr, wraps).is_none() {
            return false;
        }
        self.list(NodeKind::ArgList, T::RBrace, "the fields", Self::arg);
        self.finish();
        let mut sig = (self.tokens[..self.pos].iter().rev()).filter(|t| !t.kind.is_trivia());
        let close = sig.next().filter(|t| t.kind == T::RBrace).map(|t| t.span);
        let last = sig.next().map_or(open.end, |t| t.span.end);
        let mut edits = vec![(Span::new(before, open.end), "(".to_string())];
        if let Some(close) = close {
            edits.push((Span::new(last, close.end), ")".into()));
        }
        self.diagnostics.push(
            (msgs::foreign::STRUCT_LITERAL.error(open, &[]))
                .with_help(habits::STRUCT_LITERAL_2.say(&[]))
                .with_edits(habits::REPLACE_WITH.say(&[&"(..)"]), edits),
        );
        true
    }

    /// `[x; n]`: Rust's repeat. It reads as the one-element list it starts, which has the type
    /// `[n].filled(x)` has; `; n` stays in the tree as an error node.
    pub(in crate::parser) fn rust_repeat(&mut self) -> bool {
        if !self.at(T::Semi) {
            return false;
        }
        let semi = self.span();
        let mut depth = 0u32;
        let open = (self.tokens[..self.pos].iter().rev())
            .find(|t| {
                let opens = matches!(t.kind, T::LBracket | T::LParen | T::LBrace);
                let closes = matches!(t.kind, T::RBracket | T::RParen | T::RBrace);
                if opens && depth == 0 {
                    return true;
                }
                depth = depth + u32::from(closes) - u32::from(opens);
                false
            })
            .map_or(semi.start, |t| t.span.end);
        let x = self.src_text(open, semi.start);
        self.start(NodeKind::Error);
        self.bump_as(T::Skipped);
        let from = self.span().start;
        self.expr();
        self.finish();
        let n = self.src_text(from, self.span().start.max(from));
        let mut diag =
            (msgs::foreign::RUST_REPEAT.error(semi, &[])).with_help(habits::RUST_REPEAT.say(&[]));
        if self.at(T::RBracket) {
            let close = self.span();
            let edits = vec![
                (Span::new(open, close.start), n.clone()),
                (Span::point(close.end), format!(".filled({x})")),
            ];
            diag = diag.with_write(&format!("[{n}].filled({x})"), edits);
        }
        self.diagnostics.push(diag);
        true
    }

    /// `string::npos` or `std::string::npos`: C++'s no-match position. CP Lang's `find` gives
    /// `None` when nothing matches; the path reads as one missing value, so the comparison around
    /// it stays and its type is still checked.
    pub(in crate::parser) fn cpp_npos(&mut self) -> bool {
        let mut last = 0;
        while self.nth(last + 1) == T::ColonColon && self.nth(last + 2) == T::Ident {
            last += 2;
        }
        if !(last > 0 && habits::NPOS_WORDS.iter().any(|w| *w == self.nth_text(last))) {
            return false;
        }
        let span = Span::new(self.span().start, self.nth_span(last).end);
        self.start(NodeKind::MissingExpr);
        for _ in 0..=last {
            self.bump_as(T::Skipped);
        }
        self.finish();
        self.diagnostics.push(
            (msgs::foreign::CPP_NPOS.error(span, &[]))
                .with_help(habits::CPP_NPOS.say(&[]))
                .with_replacement(span, "None"),
        );
        true
    }

    /// `"{} {}".format(a, b)`: Python's positional format. Its empty holes are said once, at the
    /// string, with the help to write each value in its hole; the call keeps its arguments' facts.
    pub(in crate::parser) fn python_format(
        &self,
        string: Span,
        holes: &[Span],
        text: &str,
    ) -> Option<Diagnostic> {
        let format = self.at(T::Dot)
            && self.nth(1) == T::Ident
            && habits::FORMAT_WORDS.iter().any(|w| *w == self.nth_text(1));
        let empty = holes.iter().all(|h| h.text(text).trim().is_empty());
        (format && empty).then(|| {
            (msgs::foreign::PYTHON_FORMAT.error(string, &[]))
                .with_help(habits::PYTHON_FORMAT.say(&[]))
        })
    }

    /// The CP Lang type of `n, m = map(int, input().split())`, Python's read of a line of
    /// numbers, when the statement ahead is one.
    pub(in crate::parser) fn split_read_ahead(&self) -> Option<&'static str> {
        let mut eq = 1;
        while self.nth(eq) == T::Comma && self.nth(eq + 1) == T::Ident {
            eq += 2;
        }
        let read = eq > 1
            && self.nth(eq) == T::Eq
            && habits::SPLIT_READS
                .iter()
                .any(|w| *w == self.nth_text(eq + 1))
            && self.nth(eq + 2) == T::LParen;
        let ty = habits::C_CASTS
            .iter()
            .find(|c| c.0.iter().any(|w| *w == self.nth_text(eq + 3)));
        ty.filter(|_| read && self.at(T::Ident)).map(|c| c.1)
    }

    /// The read's one error, and the statement as one missing value whose tokens are skipped:
    /// none of the right side's names are CP Lang's, and binding the names to a missing value
    /// would leave their types an error no checker diagnostic explains.
    pub(in crate::parser) fn split_read(&mut self) -> bool {
        let Some(ty) = self.split_read_ahead() else {
            return false;
        };
        let (start, mut eq) = (self.span().start, 1);
        while self.nth(eq) != T::Eq {
            eq += 1;
        }
        let names = self.src_text(start, self.nth_span(eq - 1).end);
        let from = self.nth_span(eq + 1).start;
        let skip = self.nth_closes(eq + 2).unwrap_or(eq + 1);
        self.start(NodeKind::ExprStmt);
        self.start(NodeKind::MissingExpr);
        (0..=skip).for_each(|_| self.bump_as(T::Skipped));
        self.finish();
        self.finish();
        let end = self.prev_token().map_or(from, |t| t.span.end).max(from);
        let new = format!("let {names}: {ty} = read()");
        self.diagnostics.push(
            (msgs::foreign::SPLIT_READ.error(Span::new(from, end), &[]))
                .with_help(habits::TUPLE_ASSIGN.say(&[]))
                .with_replacement(Span::new(start, end), &new),
        );
        true
    }

    /// The CP Lang type of C's `string w;`, a declaration with no value, when one is ahead.
    pub(in crate::parser) fn c_decl_ahead(&self) -> Option<&'static str> {
        let ty = habits::C_DECL_TYPES.iter().find(|c| c.0 == self.text());
        ty.filter(|_| self.nth(1) == T::Ident && self.nth(2) == T::Semi)
            .map(|c| c.1)
    }

    /// `string w;`, and `string w; cin >> w;` with it: one error at the declaration, and the
    /// line as one missing value whose tokens are skipped. A name declared with no value is
    /// left unbound, as a `let` with a missing value would leave its type an unexplained error.
    /// A declare-then-read line is fixed to the read it means, `let w: Str = read()`.
    pub(in crate::parser) fn c_decl(&mut self) -> bool {
        let Some(ty) = self.c_decl_ahead() else {
            return false;
        };
        let (word, name) = (self.text(), self.nth_text(1));
        let mut last = 4;
        while !self.nth_text(last).is_empty() && self.nth_text(last).bytes().all(|b| b == b'>') {
            last += 1;
        }
        let read = habits::CIN_WORDS.contains(&self.nth_text(3))
            && last > 4
            && self.nth_text(last) == name
            && self.nth(last + 1) == T::Semi;
        let last = if read { last + 1 } else { 2 };
        let start = self.span().start;
        let (decl, line) = (
            Span::new(start, self.nth_span(2).end),
            Span::new(start, self.nth_span(last).end),
        );
        let mut diag = (msgs::foreign::LET_KEYWORD.error(decl, &[&word]))
            .with_help(habits::C_DECL_ERROR.say(&[]));
        if read {
            let new = format!("let {name}: {ty} = read()");
            diag = diag.with_replacement(line, &new);
        }
        self.start(NodeKind::ExprStmt);
        self.start(NodeKind::MissingExpr);
        (0..=last).for_each(|_| self.bump_as(T::Skipped));
        self.finish();
        self.finish();
        self.diagnostics.push(diag);
        true
    }
}
