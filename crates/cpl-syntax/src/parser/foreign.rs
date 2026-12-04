//! Other languages' spellings, read as the CP Lang they mean (the THREE_WAY pattern): one
//! diagnostic at the construct with its habit row's help and fix (`cpl_diag::habits`), and the
//! foreign signs taken as skipped text, so the tree is the one the CP Lang spelling builds and
//! every part keeps its facts.

use super::*;
use crate::ops::{self, Level};
use cpl_diag::habits;

impl Parser<'_> {
    /// The significant token before the next one.
    fn prev_token(&self) -> Option<&Token> {
        (self.tokens[..self.pos].iter().rev()).find(|t| !t.kind.is_trivia())
    }

    /// `&a`, `*it` or `f(*xs)` where an operand goes: C's address-of and dereference, and
    /// Python's unpacking. The sign is skipped; the value after it is read as written.
    pub(super) fn foreign_prefix(&mut self) {
        if self.string_prefix() {
            return;
        }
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

    /// Whether `kind` is on this line ahead, outside brackets, before a line break.
    fn on_line_ahead(&self, kind: TokenKind) -> bool {
        let mut depth = 0usize;
        for n in 1.. {
            match self.nth(n) {
                T::Newline | T::Eof => return false,
                T::LParen | T::LBracket | T::LBrace => depth += 1,
                T::RParen | T::RBracket | T::RBrace if depth == 0 => return false,
                T::RParen | T::RBracket | T::RBrace => depth -= 1,
                k if k == kind && depth == 0 => return true,
                k => debug_assert!(k != T::Newline),
            }
        }
        false
    }

    /// `c ? a : b`, C's choice, at a `?` set apart from the value before it.
    pub(super) fn c_ternary_ahead(&self) -> bool {
        let apart = self
            .prev_token()
            .is_some_and(|t| t.span.end < self.span().start);
        self.at(T::Question) && apart && self.on_line_ahead(T::Colon)
    }

    /// `a if c else b`, Python's choice, at its `if`.
    pub(super) fn python_ternary_ahead(&self) -> bool {
        self.at(T::If) && self.on_line_ahead(T::Else)
    }

    /// An expression whose operators all bind at least as tight as `min`, and at the loosest
    /// level a foreign choice after it, `c ? a : b` or `a if c else b`, read as an `IfExpr`.
    pub(super) fn chain_or_ternary(&mut self, min: Level) -> Option<(ops::Binary, Span)> {
        if min == Level::Expr && self.rust_print() {
            return None;
        }
        let (at, start) = (self.checkpoint(), self.span().start);
        let top = self.chain(min);
        if min != Level::Expr || !(self.c_ternary_ahead() || self.python_ternary_ahead()) {
            return top;
        }
        self.start_at(at, NodeKind::IfExpr);
        self.ternary(at, start);
        self.finish();
        None
    }

    /// The rest of `c ? a : b` or `a if c else b` after the value before it, read into the
    /// `IfExpr` started at `at` (`start` its text): one error with the inline `if`. C's signs are
    /// skipped; Python's `if` and `else` are the keywords they are, the branch read first.
    pub(super) fn ternary(&mut self, at: Checkpoint, start: u32) {
        let sign = self.span();
        let c = self.at(T::Question);
        let text = |p: &Self, a: u32, b: u32| p.src[a as usize..b as usize].trim().to_string();
        let first = text(self, start, sign.start);
        if c {
            self.start_at(at, NodeKind::Condition);
            self.finish();
            self.bump_as(T::Skipped);
        } else {
            self.bump();
        }
        let from = self.span().start;
        if c {
            self.expr_at(Level::Expr);
        } else {
            self.cond();
        }
        let mid = text(self, from, self.span().start.max(from));
        let wanted = if c { T::Colon } else { T::Else };
        self.start(NodeKind::ElseClause);
        let split = self.span();
        if self.at(wanted) {
            self.bump_as(if c { T::Skipped } else { T::Else });
        }
        self.expr_at(Level::Expr);
        self.finish();
        let end = self.prev_token().map_or(split.end, |t| t.span.end);
        let last = text(self, split.end, end);
        let (cond, yes) = if c { (first, mid) } else { (mid, first) };
        let ours = format!("if {cond}: {yes} else: {last}");
        let whole = Span::new(start, end);
        let diag = if c {
            (msgs::foreign::C_TERNARY.error(sign, &[]))
                .with_help(habits::C_TERNARY.say(&[]))
                .with_fix(habits::C_TERNARY_2.say(&[]), whole, &ours)
        } else {
            (msgs::foreign::PYTHON_TERNARY.error(sign, &[]))
                .with_help(habits::PYTHON_TERNARY.say(&[]))
                .with_fix(habits::WRITE.say(&[&ours]), whole, &ours)
        };
        self.diagnostics.push(diag);
    }

    /// The source text from `a` to `b`, trimmed.
    fn src_text(&self, a: u32, b: u32) -> String {
        self.src[a as usize..b as usize].trim().to_string()
    }

    /// `for x of xs`: the word read as the `in` it means, one error at it.
    pub(super) fn of_word(&mut self) -> bool {
        if !(self.at(T::Ident) && habits::IN_WORDS.contains(&self.text())) {
            return false;
        }
        let word = self.span();
        self.diagnostics.push(
            (msgs::foreign::FOR_OF.error(word, &[]))
                .with_help(habits::FOR_OF.say(&[]))
                .with_fix(habits::WRITE.say(&[&"in"]), word, "in"),
        );
        self.bump_as(T::In);
        true
    }

    /// The `(..)` group at offset `from` on one line: the offset after its `)`, and at its top
    /// level the count of `;` and the offset of the first `:` and of the first `in`.
    fn paren_group(&self, from: usize) -> Option<(usize, usize, Option<usize>, Option<usize>)> {
        let (mut depth, mut semis, mut colon, mut inn) = (0usize, 0, None, None);
        for n in from.. {
            match self.nth(n) {
                T::LParen | T::LBracket | T::LBrace => depth += 1,
                T::RParen if depth == 1 => return Some((n + 1, semis, colon, inn)),
                T::RParen | T::RBracket | T::RBrace if depth > 1 => depth -= 1,
                T::RParen | T::RBracket | T::RBrace | T::Newline | T::Eof => return None,
                T::Semi if depth == 1 => semis += 1,
                T::Colon if depth == 1 => colon = colon.or(Some(n)),
                T::In if depth == 1 => inn = inn.or(Some(n)),
                k => debug_assert!(k != T::Eof),
            }
        }
        None
    }

    /// A `for` header in parentheses, as C, C++ and Java write it: `(x in xs)`,
    /// `(int i = 0; i < n; i++)` and `(auto [u, v] : e)`, read with its body as the `for`
    /// clause it means, one error at the header. `false`, with nothing read, for any other.
    pub(super) fn c_for(&mut self) -> bool {
        let Some((end, semis, colon, inn)) =
            self.at(T::LParen).then(|| self.paren_group(0)).flatten()
        else {
            return false;
        };
        let close = self.nth_span(end - 1);
        let whole = Span::new(self.span().start, close.end);
        let inner = self.src_text(whole.start + 1, close.start);
        let to_body = if self.nth(end) == T::Colon { "" } else { ":" };
        let counted = semis == 2 && self.nth(1) == T::Ident;
        let typed = semis == 0 && inn.is_none() && colon.is_some_and(|c| c >= 3);
        if !(counted || typed || (semis == 0 && colon.is_none() && inn.is_some())) {
            return false;
        }
        self.start(NodeKind::ForClause);
        self.bump_as(T::Skipped);
        let diag = if counted {
            self.counted_for(&inner, whole, to_body)
        } else if typed {
            self.typed_for(whole, to_body)
        } else {
            self.pattern();
            self.bump();
            self.expr();
            (msgs::foreign::PAREN_FOR.error(whole, &[]))
                .with_help(habits::PAREN_FOR.say(&[]))
                .with_fix(habits::PAREN_FOR_2.say(&[]), whole, &inner)
        };
        while !matches!(self.peek(), T::RParen | T::Newline | T::Eof) {
            self.bump_as(T::Skipped);
        }
        self.bump_as(T::Skipped);
        self.finish();
        self.diagnostics.push(diag);
        self.c_body();
        true
    }

    /// `int i = 0; i < n; i++` after the `(`: `i` the pattern, `0..n` the range, the `=` read
    /// as `in` and the `;` as `..` or `..=`, the rest skipped.
    fn counted_for(&mut self, inner: &str, whole: Span, to_body: &str) -> Diagnostic {
        while self.at(T::Ident) && self.nth(1) == T::Ident {
            self.bump_as(T::Skipped);
        }
        let name = self.text().to_string();
        self.pattern();
        let mut range = None;
        if self.at(T::Eq) {
            self.bump_as(T::In);
            self.start(NodeKind::RangeExpr);
            self.expr_at(Level::BitOr);
            let bound = self.at(T::Semi) && self.nth(1) == T::Ident && self.nth_text(1) == name;
            let ops = [(T::Lt, T::DotDot), (T::LtEq, T::DotDotEq)];
            let op = (ops.into_iter().find(|&(k, _)| bound && self.nth(2) == k)).map(|(_, op)| op);
            self.bump_as(op.unwrap_or(T::DotDot));
            if let Some(op) = op {
                self.bump_as(T::Skipped);
                self.bump_as(T::Skipped);
                self.expr_at(Level::BitOr);
                range = counted(inner, &name, op == T::DotDotEq);
            }
            self.finish();
        }
        let diag = (msgs::foreign::C_FOR.error(whole, &[])).with_help(habits::C_FOR.say(&[]));
        match range {
            Some(range) => diag.with_fix(
                habits::C_FOR_2.say(&[]),
                whole,
                format!("{name} in {range}{to_body}"),
            ),
            None => diag,
        }
    }

    /// `auto [u, v] : e` after the `(`: the type words and `&` skipped, `[u, v]` read as the
    /// tuple pattern `(u, v)`, the `:` as `in`.
    fn typed_for(&mut self, whole: Span, to_body: &str) -> Diagnostic {
        let mut by_ref = false;
        while !(matches!(self.peek(), T::LBracket | T::Colon | T::Eof)
            || (self.at(T::Ident) && self.nth(1) == T::Colon))
        {
            by_ref |= matches!(self.peek(), T::Amp | T::And);
            self.bump_as(T::Skipped);
        }
        let from = self.span().start;
        if self.at(T::LBracket) {
            self.start(NodeKind::TuplePat);
            self.bump_as(T::LParen);
            self.pattern();
            while self.eat(T::Comma) {
                self.pattern();
            }
            if self.at(T::RBracket) {
                self.bump_as(T::RParen);
            }
            self.finish();
        } else {
            self.pattern();
        }
        let pat = self
            .src_text(from, self.span().start)
            .replace('[', "(")
            .replace(']', ")");
        self.bump_as(T::In);
        let seq_at = self.span().start;
        self.expr();
        let seq = self.src_text(seq_at, self.span().start);
        let diag = msgs::foreign::TYPED_FOR.error(whole, &[]);
        if by_ref {
            return diag.with_help(habits::C_RANGE_FOR_3.say(&[&seq, &seq]));
        }
        (diag.with_help(habits::C_RANGE_FOR.say(&[&pat, &seq]))).with_fix(
            habits::C_RANGE_FOR_2.say(&[]),
            whole,
            format!("{pat} in {seq}{to_body}"),
        )
    }

    /// A C body after a header: with a `:` the block; with none, the block under it or the
    /// statement on the line, `;` between statements.
    fn c_body(&mut self) {
        if self.at(T::Colon)
            || matches!(self.peek(), T::Newline | T::Eof) && self.nth(1) != T::Indent
        {
            return self.block();
        }
        self.start(NodeKind::Block);
        if self.at(T::Newline) {
            self.bump();
            self.bump();
            self.stmts_until(T::Dedent);
            self.want(T::Dedent, "the end of the block");
        } else {
            self.inline_stmt();
            while self.eat(T::Semi) && !matches!(self.peek(), T::Newline | T::Eof) {
                self.inline_stmt();
            }
        }
        self.finish();
    }

    /// `while (n--)` or `while n--:`, C's count-down, at the condition: read as `n > _` with
    /// its body, one error; the fix is `for _ in 0..n` when the body never reads `n`.
    pub(super) fn c_countdown(&mut self) -> bool {
        let p = usize::from(self.at(T::LParen));
        let sign =
            self.nth(p) == T::Ident && self.nth(p + 1) == T::Minus && self.nth(p + 2) == T::Minus;
        let after = 3 + 2 * p;
        let closed =
            p == 0 && matches!(self.nth(3), T::Colon | T::Newline) || self.nth(4) == T::RParen;
        let Some(kw) = self.prev_token().map(|t| t.span) else {
            return false;
        };
        if !(sign && closed) {
            return false;
        }
        let name = self.nth_text(p).to_string();
        let whole = Span::new(kw.start, self.nth_span(after - 1).end);
        let to_body = if self.nth(after) == T::Colon { "" } else { ":" };
        let reads = self.body_reads(after, &name);
        self.start(NodeKind::Condition);
        if p == 1 {
            self.bump_as(T::Skipped);
        }
        self.start(NodeKind::CompareExpr);
        self.postfix();
        self.bump_as(T::Gt);
        self.bump_as(T::Skipped);
        self.start(NodeKind::Missing);
        self.finish();
        self.finish();
        if p == 1 {
            self.bump_as(T::Skipped);
        }
        self.finish();
        let diag = msgs::foreign::C_DECREMENT_LOOP.error(whole, &[&name, &name]);
        self.diagnostics.push(if reads {
            diag.with_help(habits::C_COUNTDOWN_REPORT_2.say(&[&name, &name, &name]))
        } else {
            (diag.with_help(habits::C_COUNTDOWN_REPORT.say(&[&name]))).with_fix(
                habits::C_FOR_2.say(&[]),
                whole,
                format!("for _ in 0..{name}{to_body}"),
            )
        });
        self.c_body();
        true
    }

    /// Whether the body from offset `from` names `name`.
    fn body_reads(&self, from: usize, name: &str) -> bool {
        let mut depth = 0usize;
        for n in from.. {
            match self.nth(n) {
                T::Indent => depth += 1,
                T::Dedent if depth <= 1 => return false,
                T::Dedent => depth -= 1,
                T::Newline if depth == 0 && self.nth(n + 1) != T::Indent => return false,
                T::Eof => return false,
                T::Ident if self.nth_text(n) == name => return true,
                k => debug_assert!(k != T::Eof),
            }
        }
        false
    }

    /// `f"n = {n}"`: the prefix skipped, one error; every CP Lang string interpolates.
    fn string_prefix(&mut self) -> bool {
        let named = self.at(T::Ident) && habits::STRING_PREFIXES.contains(&self.text());
        if !(named && self.nth(1) == T::Str && self.glued(1)) {
            return false;
        }
        let word = self.span();
        self.diagnostics.push(
            (msgs::foreign::F_STRING_PREFIX.error(word, &[]))
                .with_help(habits::F_STRING_PREFIX.say(&[]))
                .with_fix(habits::F_STRING_PREFIX_2.say(&[]), word, ""),
        );
        self.bump_as(T::Skipped);
        true
    }

    /// `f(sep=", ")`: Python's keyword argument at its `=`, which the caller reads as `:`.
    pub(super) fn keyword_eq(&mut self) -> bool {
        if !(self.at(T::Ident) && self.nth(1) == T::Eq) {
            return false;
        }
        let (name, eq) = (self.text().to_string(), self.nth_span(1));
        let ours = format!("{name}: ");
        self.diagnostics.push(
            (msgs::foreign::KEYWORD_ARG.error(eq, &[]))
                .with_help(habits::KEYWORD_ARG.say(&[]))
                .with_fix(
                    habits::WRITE.say(&[&ours]),
                    Span::new(self.span().start, self.nth_span(2).start),
                    &ours,
                ),
        );
        true
    }

    /// `|a, b|` at offset `k`: Rust's closure parameters.
    pub(super) fn pipes_ahead(&self, k: usize) -> bool {
        for n in (k + 1..).step_by(2) {
            let next = self.nth(n + 1);
            if self.nth(n) != T::Ident || !matches!(next, T::Comma | T::Pipe) {
                return false;
            }
            if next == T::Pipe {
                return true;
            }
        }
        false
    }

    /// Rust's `|a, b|` as the lambda's parameters, one error; the closing `|` is read as the
    /// `=>` by `lambda_arrow`.
    pub(super) fn pipe_params(&mut self) -> bool {
        if !self.at(T::Pipe) {
            return false;
        }
        let close = (1..).find(|&n| self.nth(n) == T::Pipe).unwrap_or(1);
        let bars = Span::new(self.span().start, self.nth_span(close).end);
        self.start(NodeKind::ParamList);
        self.bump_as(T::Skipped);
        let mut names = Vec::new();
        while self.at(T::Ident) {
            names.push(self.text().to_string());
            self.pattern_atom();
            if !self.eat(T::Comma) {
                break;
            }
        }
        self.finish();
        let ours = match names.as_slice() {
            [one] => format!("{one} =>"),
            many => format!("({}) =>", many.join(", ")),
        };
        self.diagnostics.push(
            (msgs::foreign::RUST_CLOSURE.error(bars, &[]))
                .with_help(habits::RUST_CLOSURE.say(&[]))
                .with_fix(habits::WRITE.say(&[&ours]), bars, &ours),
        );
        true
    }

    /// A lambda's `->` (Java, Kotlin) or Rust's closing `|`, read as its `=>`.
    pub(super) fn lambda_arrow(&mut self) -> bool {
        if self.at(T::Arrow) {
            let arrow = self.span();
            self.diagnostics.push(
                (msgs::foreign::ARROW_LAMBDA.error(arrow, &[]))
                    .with_help(habits::ARROW_LAMBDA.say(&[]))
                    .with_fix(habits::WRITE.say(&[&"=>"]), arrow, "=>"),
            );
        } else if !self.at(T::Pipe) {
            return false;
        }
        self.bump_as(T::FatArrow);
        true
    }

    /// `println!("{} {}", a, b)`: Rust's print macro, read as the tuple of its values (the
    /// format string skipped: its `{}` are no holes), one error, and `print(a, b)` when the
    /// format string only places each value with spaces between.
    fn rust_print(&mut self) -> bool {
        let named = (habits::PRINT_MACROS.iter()).find(|m| self.at(T::Ident) && m.0 == self.text());
        let shape = self.nth(1) == T::Bang && self.glued(1) && self.nth(2) == T::LParen;
        let (Some(&(name, ends_line)), true) = (named, shape) else {
            return false;
        };
        let Some((end, ..)) = self.paren_group(2) else {
            return false;
        };
        let whole = Span::new(self.span().start, self.nth_span(end - 1).end);
        self.bump_as(T::Skipped);
        self.bump_as(T::Skipped);
        self.start(NodeKind::TupleExpr);
        self.bump();
        let format = self.at(T::Str).then(|| self.text().to_string());
        if format.is_some() {
            self.bump_as(T::Skipped);
        }
        let mut args = Vec::new();
        while self.eat(T::Comma) && !self.at(T::RParen) {
            let from = self.span().start;
            self.expr();
            args.push(self.src_text(from, self.span().start));
        }
        while !matches!(self.peek(), T::RParen | T::Newline | T::Eof) {
            self.bump_as(T::Skipped);
        }
        self.eat(T::RParen);
        self.finish();
        let mut diag = (msgs::foreign::RUST_PRINT.error(whole, &[&name]))
            .with_help(habits::RUST_PRINT.say(&[]));
        let format = format.unwrap_or_default();
        let inner = format.trim_matches('"');
        let holes: Vec<&str> = inner.split("{}").collect();
        let spaced = holes.len() == args.len() + 1
            && holes.first() == Some(&"")
            && holes.last() == Some(&"")
            && holes[1..holes.len() - 1].iter().all(|gap| *gap == " ");
        let ours = match args.is_empty() {
            true => format!("print({format})"),
            false => format!("print({})", args.join(", ")),
        };
        if ends_line && (spaced || args.is_empty()) {
            diag = diag.with_fix(habits::WRITE.say(&[&ours]), whole, &ours);
        }
        self.diagnostics.push(diag);
        true
    }
}

/// `lo..hi` for the C header `inner` that counts `name` up by one, or `None` for another.
fn counted(inner: &str, name: &str, closed: bool) -> Option<String> {
    let parts: Vec<&str> = inner.split(';').map(str::trim).collect();
    let [init, cond, step] = parts.as_slice() else {
        return None;
    };
    let lo = init.split_once('=')?.1.trim();
    let hi = cond.strip_prefix(name)?.trim_start();
    let hi = hi.strip_prefix(if closed { "<=" } else { "<" })?.trim();
    let step = step.replace(' ', "");
    let ups = [
        format!("{name}++"),
        format!("++{name}"),
        format!("{name}+=1"),
    ];
    let op = if closed { "..=" } else { ".." };
    ups.contains(&step).then(|| format!("{lo}{op}{hi}"))
}

impl Parser<'_> {
    /// `!in`, the C-family spelling of `not in`, at its `!`: one error, read as `not`.
    pub(super) fn bang_not(&mut self) -> bool {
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
    pub(super) fn is_target(&mut self) {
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
    pub(super) fn index_item(&mut self) {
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
}
