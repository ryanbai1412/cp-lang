//! Expressions: precedence climbing over `ops`'s table.

use super::*;
use crate::grammar::Contextual;
use crate::literal::{self, FmtSpec, StrPart};
use crate::ops::{self, Assoc, BinOp, Kind, Level};

/// Tokens that can begin an operand.
fn begins_operand(kind: TokenKind) -> bool {
    matches!(
        kind,
        T::Ident
            | T::Int
            | T::Float
            | T::Str
            | T::RawStr
            | T::Char
            | T::True
            | T::False
            | T::SelfKw
            | T::LParen
            | T::LBracket
            | T::LBrace
            | T::At
    ) || ops::prefix(kind).is_some()
        || ops::RANGE.contains(&kind)
}

impl Parser<'_> {
    pub(super) fn expr(&mut self) {
        match self.peek() {
            T::If => self.nested(Nest::Expr, |p| {
                p.if_clauses(NodeKind::IfExpr, |p| {
                    if p.want(T::Colon, "`:` and the value") {
                        p.value_body();
                    }
                })
            }),
            T::Match => self.nested(Nest::Expr, Self::match_expr),
            _ if self.lambda_ahead() => self.nested(Nest::Expr, Self::lambda),
            _ => {
                self.expr_at(Level::Expr);
            }
        }
    }

    /// Whether a `move` starts the lambda ahead: `move x =>` or `move (...) =>`.
    fn move_ahead(&self) -> bool {
        self.word() == Some(Contextual::Move) && matches!(self.nth(1), T::Ident | T::LParen)
    }

    /// `x =>` or `(...) =>` / `(...) ->`, maybe after `move`.
    fn lambda_ahead(&self) -> bool {
        let k = usize::from(self.move_ahead());
        match self.nth(k) {
            T::Ident => matches!(self.nth(k + 1), T::FatArrow | T::Arrow),
            T::Pipe => self.pipes_ahead(k),
            T::LParen => self
                .nth_closes(k)
                .is_some_and(|n| matches!(self.nth(n + 1), T::FatArrow | T::Arrow)),
            _ => false,
        }
    }

    fn lambda(&mut self) {
        self.start(NodeKind::LambdaExpr);
        if self.move_ahead() {
            self.bump_word(Contextual::Move);
        }
        if self.at(T::LParen) {
            self.list(
                NodeKind::ParamList,
                T::RParen,
                "the lambda's parameters",
                |p| {
                    p.eat(T::Mut);
                    p.pattern();
                    if p.eat(T::Colon) {
                        p.ty();
                    }
                },
            );
            if self.eat(T::Arrow) {
                self.ty();
            }
        } else if !self.pipe_params() {
            self.start(NodeKind::ParamList);
            self.pattern();
            self.finish();
        }
        if self.lambda_arrow() || self.want(T::FatArrow, "`=>` before the lambda's body") {
            self.arm_body();
        }
        self.finish();
    }

    /// An expression whose operators all bind at least as tight as `min`; the operator of its
    /// outermost node and where it is written, when that node is a binary one.
    pub(super) fn expr_at(&mut self, min: Level) -> Option<(ops::Binary, Span)> {
        self.nested(Nest::Expr, |p| p.chain_or_ternary(min))
    }

    pub(super) fn chain(&mut self, min: Level) -> Option<(ops::Binary, Span)> {
        self.foreign_prefix();
        let (at, start, mut top, mut wraps) = (self.checkpoint(), self.span().start, None, 0);
        self.operand(min);
        loop {
            let kind = self.peek();
            if ops::RANGE.contains(&kind) && min <= Level::Range {
                self.wrap_at(at, NodeKind::RangeExpr, &mut wraps)?;
                self.range_rest();
                self.finish();
                top = None;
                continue;
            }
            if let Some(word) = self.word() {
                if matches!(word, Contextual::Max | Contextual::Min)
                    && min <= Level::Compare
                    && self.nth(1) == T::Eq
                    && self.glued(1)
                {
                    self.wrap_at(at, NodeKind::KeepExpr, &mut wraps)?;
                    self.bump_word(word);
                    self.bump();
                    // `place max= expr` (01:526): the whole expression, `?? d` included.
                    self.expr();
                    self.finish();
                    top = None;
                    continue;
                }
                if word == Contextual::By && min <= Level::Range {
                    self.wrap_at(at, NodeKind::RangeExpr, &mut wraps)?;
                    self.bump_word(word);
                    self.expr_at(Level::BitOr);
                    self.finish();
                    top = None;
                    continue;
                }
            }
            let Some(op) = self.binary_here() else { break };
            if op.level < min {
                break;
            }
            self.wraps_again(at, &mut wraps)?;
            match op.assoc {
                Assoc::Chain => {
                    self.start_at(at, NodeKind::CompareExpr);
                    while self.binary_here().is_some_and(|b| b.assoc == Assoc::Chain) {
                        self.bump_compare_op();
                        self.expr_at(Level::Range);
                    }
                    self.finish();
                    top = None;
                }
                Assoc::Left | Assoc::Right => {
                    self.start_at(at, NodeKind::BinExpr);
                    let op_span = self.nth_span(0);
                    self.bump_op();
                    let rhs = match (op.assoc, op.level) {
                        (_, Level::Pow) => Level::Unary,
                        (Assoc::Right, l) => l,
                        (_, l) => l.tighter(),
                    };
                    let rhs_start = self.nth_span(0).start;
                    let inner = self.expr_at(rhs);
                    match op.kind {
                        Kind::Bin(BinOp::Spaceship) => self.three_way(start, op_span),
                        Kind::Bin(BinOp::Coalesce) => {
                            self.coalesce_mixed(start, op_span, rhs_start, inner)
                        }
                        _ => {}
                    }
                    self.finish();
                    top = Some((op, op_span));
                }
            }
        }
        top
    }

    /// The end of the last token read that is not trivia, or `or` when there is none.
    fn written_end(&self, or: u32) -> u32 {
        (self.tokens[..self.pos].iter().rev())
            .find(|t| !t.kind.is_trivia())
            .map_or(or, |t| t.span.end)
    }

    /// `a ?? b + c` reads two ways, so it has to say which (R01.5.6). A way out on the right
    /// (`o ?? return -1`) reads one way. The checker judges an operator on the left, since a
    /// step along a domain (`i + 1 ?? I.last`) reads one way too.
    fn coalesce_mixed(
        &mut self,
        start: u32,
        op: Span,
        rhs_start: u32,
        inner: Option<(ops::Binary, Span)>,
    ) {
        let arithmetic = |b: &ops::Binary| {
            matches!(
                b.kind,
                Kind::Bin(BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem)
            )
        };
        let Some((mixed, at)) = inner.filter(|(b, _)| arithmetic(b)) else {
            return;
        };
        let end = self.written_end(at.end);
        let src = self.src;
        let text = |from: u32, to: u32| src[from as usize..to as usize].trim();
        let (lhs, side) = (text(start, op.start), text(rhs_start, end));
        let (l, r) = (text(rhs_start, at.start), text(at.end, end));
        let help = format!(
            "write `({lhs} ?? {l}) {} {r}` to use whichever is taken, or `{lhs} ?? ({side})` for a default that is worked out",
            mixed.spelling
        );
        self.diagnostics.push(
            cpl_diag::msgs::syntax::COALESCE_MIXED
                .error(Span::new(rhs_start, end), &[])
                .with_help(help),
        );
    }

    /// `a <=> b`, which CP Lang spells `cmp(a, b)` (decision 4.5).
    fn three_way(&mut self, start: u32, op: Span) {
        let end = self.written_end(op.end);
        let src = self.src;
        let l = src[start as usize..op.start as usize].trim_end();
        let r = src[op.end as usize..end as usize].trim_start();
        let ours = format!("cmp({l}, {r})");
        self.diagnostics.push(
            cpl_diag::msgs::foreign::THREE_WAY
                .error(op, &[])
                .with_help(cpl_diag::habits::THREE_WAY.say(&[]))
                .with_replacement(Span::new(start, end), &ours),
        );
    }

    /// The binary operator here: `ops::BINARY`'s, or `not in`.
    fn binary_here(&self) -> Option<ops::Binary> {
        if self.no_gt && matches!(self.peek(), T::Gt | T::Shr | T::GtEq) {
            return None;
        }
        if self.no_and && self.at(T::And) {
            return None;
        }
        if (self.at(T::Not) || self.at(T::Bang) && self.glued(1)) && self.nth(1) == T::In {
            return ops::binary(T::In);
        }
        // `a || b` and `a && b` are C's `or` and `and`: read so, with one error (`bump_op`).
        if matches!(self.peek(), T::Pipe | T::Amp) && self.nth(1) == self.peek() && self.glued(1) {
            return ops::binary(if self.at(T::Amp) { T::And } else { T::Or });
        }
        ops::binary(self.peek())
    }

    fn bump_compare_op(&mut self) {
        if self.at(T::Not) || self.bang_not() {
            self.bump_as(T::Not);
        }
        self.bump();
    }

    /// After a range's low end: `..` or `..=`, the high end if one is
    /// written, and `by step`.
    fn range_rest(&mut self) {
        let inclusive = self.at(T::DotDotEq);
        self.bump();
        if begins_operand(self.peek()) {
            self.expr_at(Level::BitOr);
        } else if inclusive {
            self.recover(codes::EXPECTED_EXPR, "the end of the range after `..=`");
        }
        if self.word() == Some(Contextual::By) || self.step_word() {
            self.bump_as(T::Word);
            self.expr_at(Level::BitOr);
        }
    }

    /// A prefix operator and its operand, a range with no low end, or a
    /// postfix expression.
    fn operand(&mut self, min: Level) {
        if self.op_value_ahead() {
            return self.postfix();
        }
        if self.at(T::Mut) {
            self.start(NodeKind::MutExpr);
            self.bump();
            self.postfix();
            return self.finish();
        }
        // `else: return None`: a branch that leaves.
        if matches!(self.peek(), T::Return | T::Break | T::Continue) {
            return self.simple();
        }
        if let Some(level) =
            ops::prefix(self.peek()).filter(|_| !(self.at(T::Not) && self.nth(1) == T::In))
        {
            self.start(NodeKind::PrefixExpr);
            self.bump();
            self.expr_at(level.max(min.min(Level::Unary)));
            self.finish();
            return;
        }
        if ops::RANGE.contains(&self.peek()) && min <= Level::Range {
            self.start(NodeKind::RangeExpr);
            self.range_rest();
            self.finish();
            return;
        }
        self.postfix();
    }

    pub(super) fn postfix(&mut self) {
        let at = self.checkpoint();
        self.primary();
        let mut wraps = 0;
        loop {
            let node = match self.peek() {
                T::LParen => {
                    if self.wrap_at(at, NodeKind::CallExpr, &mut wraps).is_none() {
                        return;
                    }
                    self.list(NodeKind::ArgList, T::RParen, "the argument list", Self::arg);
                    self.finish();
                    continue;
                }
                T::LBracket => {
                    if self.wrap_at(at, NodeKind::IndexExpr, &mut wraps).is_none() {
                        return;
                    }
                    self.list(NodeKind::IndexList, T::RBracket, "the index", |p| {
                        p.index_item()
                    });
                    self.finish();
                    continue;
                }
                T::LBrace if self.struct_literal(at, &mut wraps) => continue,
                T::Dot => NodeKind::FieldExpr,
                T::Question if !self.c_ternary_ahead() => NodeKind::TryExpr,
                // `x !in xs` is a foreign `not in`, not an unwrap.
                T::Bang if !(self.nth(1) == T::In && self.glued(1)) => NodeKind::UnwrapExpr,
                T::Ident
                    if self.word() == Some(Contextual::With)
                        && self.nth(1) == T::Ident
                        && self.nth(2) == T::Colon =>
                {
                    if self.wrap_at(at, NodeKind::WithExpr, &mut wraps).is_none() {
                        return;
                    }
                    self.bump_word(Contextual::With);
                    loop {
                        self.start(NodeKind::RecordField);
                        self.bump();
                        self.bump();
                        self.expr();
                        self.finish();
                        if !(self.at(T::Comma)
                            && self.nth(1) == T::Ident
                            && self.nth(2) == T::Colon)
                        {
                            break;
                        }
                        self.bump();
                    }
                    self.finish();
                    continue;
                }
                T::Ident if self.word() == Some(Contextual::Is) => {
                    if self.wrap_at(at, NodeKind::IsExpr, &mut wraps).is_none() {
                        return;
                    }
                    self.bump_word(Contextual::Is);
                    self.is_target();
                    self.finish();
                    continue;
                }
                _ => break,
            };
            // A method's type arguments may wrap it once more.
            wraps += 1;
            if self.wrap_at(at, node, &mut wraps).is_none() {
                return;
            }
            let dot = self.span().end;
            self.bump();
            if node == NodeKind::FieldExpr {
                self.field_name(dot);
                self.finish();
                // `"1 2".parse<[2]Int>()`: a method's type arguments.
                self.type_args_after(at, false);
                continue;
            }
            self.finish();
        }
    }

    /// `<T>` after a name or a method, when [`Self::type_args_ahead`]; a
    /// `::<T>` is E0503 and its fix deletes `::` (R01.3.4).
    fn type_args_after(&mut self, at: Checkpoint, upper: bool) {
        if self.at(T::ColonColon) && self.nth(1) == T::Lt {
            let cc = self.span();
            let err = msgs::syntax::TURBOFISH.error(cc, &[]);
            self.diagnostics.push(err.with_fix("delete `::`", cc, ""));
            self.start(NodeKind::Error);
            self.bump();
            self.finish();
        } else if !(self.at(T::Lt) && self.type_args_ahead(upper)) || self.empty_type_args() {
            return;
        }
        self.start_at(at, NodeKind::GenericExpr);
        self.generic_args();
        self.finish();
    }

    pub(super) fn arg(&mut self) {
        let lent = self.address_arg();
        if !lent {
            self.foreign_prefix();
        }
        self.start(NodeKind::Arg);
        if lent {
            self.bump_as(T::Mut);
        } else if (self.nth(1) == T::Colon || self.keyword_eq())
            && (self.at(T::Ident) || self.peek().spelling().is_some())
        {
            self.bump();
            self.bump_as(T::Colon);
            // `f(by:)` passes the variable `by`.
            if matches!(self.peek(), T::Comma | T::RParen) {
                return self.finish();
            }
        }
        self.eat(T::Mut);
        let at = self.checkpoint();
        self.expr();
        if self.at(T::For) {
            self.start_at(at, NodeKind::GeneratorExpr);
            self.clauses();
            self.finish();
        }
        self.finish();
    }

    /// `for p in xs if c, q in ys`: a comprehension's or generator's clauses, the first
    /// holding the `for` (01:298, 353). A `,` not before `p in e` ends them.
    fn clauses(&mut self) {
        self.start(NodeKind::CompClause);
        self.bump();
        loop {
            self.pattern();
            if self.want(T::In, "`in` and what to walk") {
                self.expr_at(Level::Expr);
            }
            while self.eat(T::If) {
                self.filter();
            }
            self.finish();
            if self.at(T::For) {
                self.second_for();
                self.start(NodeKind::CompClause);
                continue;
            }
            if !(self.at(T::Comma) && self.clause_after_comma()) {
                break;
            }
            self.bump();
            self.start(NodeKind::CompClause);
        }
    }

    /// `[e for x in xs for y in ys]`: clauses are joined with `,` (decision 660).
    fn second_for(&mut self) {
        let word = self.span();
        let prev = (self.tokens[..self.pos].iter().rev())
            .find(|t| !t.kind.is_trivia())
            .map_or(word.start, |t| t.span.end);
        let err = msgs::syntax::SECOND_FOR.error(word, &[]);
        let fix = Span::new(prev, word.end);
        self.diagnostics.push(err.with_replacement(fix, ","));
        self.start(NodeKind::Error);
        self.bump();
        self.finish();
    }

    /// An operator alone where a value goes: `fold(+, xs)`, `(+)`.
    fn op_value_ahead(&self) -> bool {
        let k = self.peek();
        (ops::binary(k).is_some() || ops::prefix(k).is_some())
            && !matches!(k, T::Not)
            && matches!(self.nth(1), T::Comma | T::RParen)
    }

    /// `Name<..>` reads as type arguments when they close and what follows
    /// can follow a value. A lowercase fn takes them before a call or an
    /// expression's end (R01.3.4), and only when no argument is a bare
    /// lowercase name, so `a < b > (c)` and `a < b > c` stay comparisons.
    fn type_args_ahead(&self, upper: bool) -> bool {
        let (mut depth, mut nest) = (0i32, 0i32);
        let (mut seg, mut lower) = (0usize, false);
        for n in 0.. {
            let k = self.nth(n);
            let at_top = depth == 1 && nest == 0;
            match k {
                T::Lt => depth += 1,
                T::Gt => depth -= 1,
                T::Shr => depth -= 2,
                T::LParen | T::LBracket => nest += 1,
                T::RParen | T::RBracket => nest -= 1,
                T::Newline | T::Indent | T::Dedent | T::Eof | T::Semi | T::FatArrow => {
                    return false
                }
                T::Eq | T::EqEq | T::NotEq | T::LtEq | T::GtEq | T::And | T::Or | T::OpEq
                    if nest == 0 =>
                {
                    return false
                }
                T::Colon if nest == 0 => return false,
                _ => {}
            }
            // Below zero the arguments ended; past the cap they are too deep to read either way.
            if nest < 0 || nest.max(depth) > MAX_NEST as i32 {
                return false;
            }
            if at_top && matches!(k, T::Comma | T::Gt | T::Shr) {
                if seg == 1 && lower {
                    // A type at line end or with an attached member (`T<n>.m`).
                    // Let type checking explain what `n` must be.
                    return upper
                        && depth == 0
                        && (matches!(self.nth(n + 1), T::Newline | T::Eof | T::Dedent | T::Semi)
                            || self.nth(n + 1) == T::Dot && self.glued(n + 1));
                }
                seg = 0;
            } else if n > 0 && at_top {
                seg += 1;
                lower = k == T::Ident && self.nth_lower(n);
            }
            if depth < 0 {
                return false;
            }
            if depth == 0 && n > 0 {
                let next = self.nth(n + 1);
                return if upper {
                    matches!(
                        next,
                        T::LParen
                            | T::Dot
                            | T::ColonColon
                            | T::Comma
                            | T::RParen
                            | T::RBracket
                            | T::RBrace
                            | T::Colon
                            | T::If
                            | T::Newline
                            | T::Eof
                            | T::Dedent
                            | T::Semi
                            | T::Eq
                    )
                } else {
                    matches!(
                        next,
                        T::LParen
                            | T::RParen
                            | T::RBracket
                            | T::RBrace
                            | T::Comma
                            | T::Newline
                            | T::Eof
                            | T::Dedent
                            | T::Semi
                    )
                };
            }
        }
        false
    }

    fn nth_lower(&self, n: usize) -> bool {
        self.nth_index(n).is_some_and(|i| {
            self.tokens[i]
                .span
                .text(self.src)
                .starts_with(|c: char| c.is_lowercase())
        })
    }

    /// A string literal. An interpolating one is split losslessly: the text
    /// around its holes as `StrText` tokens, and each `{..}` an `Interp`
    /// whose value is parsed as an expression (R10.3.2).
    fn string(&mut self) {
        let token = self.tokens[self.pos];
        let text = token.span.text(self.src);
        let holes: Vec<Span> = (literal::string_parts(text).into_iter())
            .filter_map(|p| match p {
                StrPart::Expr(s) => Some(s),
                StrPart::Text(_) => None,
            })
            .collect();
        self.start(NodeKind::Literal);
        if holes.is_empty() {
            self.bump();
            self.finish();
            return;
        }
        let mut found = Vec::new();
        let mut at = 0;
        for &hole in &holes {
            let open = hole.start as usize - 1;
            if open > at {
                self.b.token(T::StrText, &text[at..open]);
            }
            let closed = text.as_bytes().get(hole.end as usize) == Some(&b'}');
            let (node, diags) = interp(hole.text(text), closed);
            self.b.node(node);
            let by = token.span.start + hole.start;
            found.extend(diags.into_iter().map(|d| d.shift(by)));
            at = hole.end as usize + usize::from(closed);
        }
        if at < text.len() {
            self.b.token(T::StrText, &text[at..]);
        }
        self.pos += 1;
        self.emitted = self.pos;
        self.skip_trivia();
        self.finish();
        // One string, one diagnostic.
        let format = self.python_format(token.span, &holes, text);
        self.diagnostics.extend(format.or(found.into_iter().next()));
    }

    fn primary(&mut self) {
        match self.peek() {
            T::Str => self.string(),
            T::Int | T::Float | T::RawStr | T::Char | T::True | T::False => {
                self.leaf(NodeKind::Literal)
            }
            T::Ident if self.word() == Some(Contextual::Wildcard) => self.leaf(NodeKind::HoleExpr),
            T::Ident if self.cpp_npos() => {}
            T::Ident | T::SelfKw => {
                let upper = self.text().starts_with(|c: char| c.is_uppercase());
                let at = self.checkpoint();
                self.start(NodeKind::NameRef);
                self.bump();
                self.finish();
                self.type_args_after(at, upper);
            }
            k if self.op_value_ahead() => {
                debug_assert!(ops::binary(k).is_some() || ops::prefix(k).is_some());
                self.start(NodeKind::OpValue);
                self.bump();
                self.finish();
            }
            T::At if self.nth_word(1) == Some(Contextual::Intrinsic) => {
                self.intrinsic(Contextual::Intrinsic)
            }
            T::At if self.nth_word(1) == Some(Contextual::Cpp) => self.intrinsic(Contextual::Cpp),
            T::LBrace => self.block_expr(),
            T::Dot if matches!(self.nth(1), T::Int | T::Ident) => {
                self.start(NodeKind::FieldFn);
                self.bump();
                self.bump();
                self.finish();
            }
            T::LParen => self.paren(),
            T::LBracket => self.bracket(),
            _ => self.recover_as(NodeKind::MissingExpr, codes::EXPECTED_EXPR, "an expression"),
        }
    }

    /// `{ s; s; value }`: statements, then the block's value.
    fn block_expr(&mut self) {
        self.start(NodeKind::BlockExpr);
        self.bump();
        while !matches!(self.peek(), T::RBrace | T::Newline | T::Eof | T::Dedent) {
            if self.at(T::Domain) {
                let at = self.checkpoint();
                self.domain_decl(at);
            } else {
                self.simple();
            }
            // `{ if c:\n return 1\n n }`: a statement whose indented block
            // closed ends there, as `;` ends one (R01.7.6).
            let closed = (self.tokens[..self.pos].iter().rev())
                .find(|t| !t.kind.is_trivia())
                .is_some_and(|t| t.kind == T::Dedent);
            if !self.eat(T::Semi) && !closed {
                break;
            }
        }
        self.want(T::RBrace, "`}` to close the block");
        self.finish();
    }

    /// `[a, b]`, `[k: v]`, `[:]`, `[body for p in xs]`, `[n] value`, or a
    /// table `[D] d => body`.
    fn bracket(&mut self) {
        if self.table_ahead() {
            return self.table();
        }
        let at = self.checkpoint();
        self.bump();
        if self.at(T::Colon) && self.nth(1) == T::RBracket {
            self.bump();
            self.bump();
            return self.wrap(at, NodeKind::MapExpr);
        }
        if self.eat(T::RBracket) {
            return self.wrap(at, NodeKind::ListExpr);
        }
        let first = self.checkpoint();
        self.expr();
        if self.at(T::For) {
            self.clauses();
            self.want(T::RBracket, "`]` to close the comprehension");
            return self.wrap(at, NodeKind::CompExpr);
        }
        if self.eat(T::Colon) {
            self.expr();
            self.wrap(first, NodeKind::MapEntry);
            while self.eat(T::Comma) && !self.at(T::RBracket) {
                let entry = self.checkpoint();
                self.expr();
                if self.want(T::Colon, "`:` between a key and its value") {
                    self.expr();
                }
                self.wrap(entry, NodeKind::MapEntry);
            }
            self.want(T::RBracket, "`]` to close the map");
            return self.wrap(at, NodeKind::MapExpr);
        }
        let comma = self.rust_repeat() || self.at(T::Comma);
        while self.eat(T::Comma) && !self.at(T::RBracket) {
            self.expr();
        }
        let closed = self.want(T::RBracket, "`]` to close the list");
        self.wrap(at, NodeKind::ListExpr);
        let fill = matches!(
            self.peek(),
            T::Int | T::Float | T::Str | T::Char | T::True | T::False | T::Minus | T::LParen
        ) || (self.at(T::Ident) && self.word() != Some(Contextual::Where));
        if closed && !comma && fill {
            self.expr();
            self.wrap(at, NodeKind::TableFill);
        }
    }

    /// `@intrinsic("name")` or `@cpp("code")`, with `word` the one written.
    fn intrinsic(&mut self, word: Contextual) {
        self.start(NodeKind::IntrinsicExpr);
        self.bump();
        self.bump_word(word);
        if self.want(T::LParen, "`(` and a string") {
            self.want(T::Str, "a string");
            self.want(T::RParen, "`)`");
        }
        self.finish();
    }

    fn wrap(&mut self, at: Checkpoint, kind: NodeKind) {
        self.start_at(at, kind);
        self.finish();
    }

    /// `[..]` then a name or `(..)`, then `=>`.
    fn table_ahead(&self) -> bool {
        self.nth_closes(0).is_some_and(|n| match self.nth(n + 1) {
            T::Ident => self.nth(n + 2) == T::FatArrow,
            T::LParen => self.paren_then_arrow(n + 1),
            _ => false,
        })
    }

    fn paren_then_arrow(&self, from: usize) -> bool {
        let mut depth = 0usize;
        for n in from.. {
            match self.nth(n) {
                // A group nested past the cap is too deep to read either way.
                T::LParen | T::LBracket if depth == MAX_NEST as usize => return false,
                T::LParen | T::LBracket => depth += 1,
                T::RParen | T::RBracket => {
                    depth -= 1;
                    if depth == 0 {
                        return self.nth(n + 1) == T::FatArrow;
                    }
                }
                T::Newline | T::Eof => return false,
                _ => {}
            }
        }
        false
    }

    fn table(&mut self) {
        self.start(NodeKind::TableExpr);
        self.list(NodeKind::Dims, T::RBracket, "the table's domains", |p| {
            p.targ()
        });
        if self.at(T::LParen) {
            self.list(
                NodeKind::ParamList,
                T::RParen,
                "the table's parameters",
                |p| p.pattern(),
            );
        } else {
            self.start(NodeKind::ParamList);
            self.pattern();
            self.finish();
        }
        if self.want(T::FatArrow, "`=>` before the table's body") {
            self.arm_body();
        }
        self.finish();
    }

    /// Whether the parentheses at the cursor hold a record: a `name:` or a
    /// `without` at their top level. One pass to the closing `)`.
    fn record_ahead(&self) -> bool {
        let mut toks = (self.tokens[self.pos..].iter())
            .filter(|t| !t.kind.is_trivia())
            .skip(1)
            .peekable();
        let (mut depth, mut start) = (0usize, true);
        while let Some(t) = toks.next() {
            match t.kind {
                T::Eof => return false,
                T::LParen | T::LBracket | T::LBrace => depth += 1,
                T::RParen | T::RBracket | T::RBrace if depth == 0 => return false,
                T::RParen | T::RBracket | T::RBrace => depth -= 1,
                T::Comma if depth == 0 => {
                    start = true;
                    continue;
                }
                T::Ident if depth == 0 => {
                    let word = crate::grammar::contextual(t.span.text(self.src));
                    let named = start && toks.peek().is_some_and(|n| n.kind == T::Colon);
                    if named || word == Some(Contextual::Without) {
                        return true;
                    }
                }
                _ => {}
            }
            start = false;
        }
        false
    }

    /// `(e)`, a tuple `()`, `(a,)`, `(a, b)`, or a record `(x: 1, y:)`,
    /// `(..a, to: u)`, `(to: e.v, ..e without (u, v))` (R12.11.4).
    fn paren(&mut self) {
        if self.c_cast() {
            return;
        }
        let mut elems = 0;
        let mut comma = false;
        let mut record = self.record_ahead();
        let rest = record;
        let outer = std::mem::replace(&mut self.no_gt, false);
        self.list(NodeKind::TupleExpr, T::RParen, "the parentheses", |p| {
            elems += 1;
            if rest && p.at(T::DotDot) {
                p.start(NodeKind::RecordRest);
                p.bump();
                p.expr_at(Level::BitOr);
                if p.word() == Some(Contextual::Without) {
                    p.row_without();
                }
                p.finish();
            } else if p.at(T::Ident) && p.nth(1) == T::Colon {
                record = true;
                p.start(NodeKind::RecordField);
                p.bump();
                p.bump();
                if !matches!(p.peek(), T::Comma | T::RParen) {
                    p.expr();
                }
                p.finish();
            } else {
                let at = p.checkpoint();
                p.expr();
                if p.at(T::OpEq) && p.text() == "??=" {
                    p.start_at(at, NodeKind::FillExpr);
                    p.bump();
                    p.expr();
                    p.finish();
                }
            }
            comma |= p.at(T::Comma);
        });
        self.no_gt = outer;
        if record {
            self.b.relabel_last(NodeKind::RecordExpr);
        } else if elems == 1 && !comma {
            // Re-label: a single element with no comma is a parenthesized
            // expression. The tuple node is replaced in place.
            self.b.relabel_last(NodeKind::ParenExpr);
        }
    }
}

pub(super) fn begins_pattern(kind: TokenKind) -> bool {
    matches!(
        kind,
        T::Ident
            | T::LParen
            | T::Int
            | T::Float
            | T::Str
            | T::RawStr
            | T::Char
            | T::True
            | T::False
            | T::Minus
    )
}

/// One `{..}` of a string, from what its braces hold; the diagnostics'
/// spans are relative to `inner`.
fn interp(inner: &str, closed: bool) -> (GreenNode, Vec<Diagnostic>) {
    let lexed = lex(inner);
    let tokens = lexed.lossless(inner);
    let mut p = Parser::new(inner, &tokens);
    p.b.start_node(NodeKind::Interp);
    p.b.token(T::LBrace, "{");
    p.expr();
    // The value ends at a `:`; the rest is how to write it, not code.
    let colon = p.at(T::Colon).then(|| p.span());
    if let Some(colon) = colon {
        p.flush();
        p.b.token(T::Colon, ":");
        let written = &inner[colon.end as usize..];
        if !written.is_empty() {
            p.b.token(T::StrText, written);
        }
        if FmtSpec::parse(written).is_none() {
            let at = Span::new(colon.start, inner.len() as u32);
            let help = "a format is a width (`:5`, `:05`), digits after the point \
                        (`:.3`, `:8.3f`), `:x` or `:b`";
            (p.diagnostics).push(
                msgs::syntax::BAD_NUMBER_FORMAT
                    .error(at, &[&written])
                    .with_help(help),
            );
        }
        p.pos = p.tokens.len();
        p.emitted = p.pos;
    } else if !matches!(p.peek(), T::Newline | T::Eof) {
        p.error_here(codes::UNEXPECTED_TOKEN, "`}` to end the interpolation");
        p.start(NodeKind::Error);
        while !matches!(p.peek(), T::Newline | T::Eof) {
            p.bump();
        }
        p.finish();
    }
    // What is left is trivia and the end of `inner`'s file, which is no text.
    for t in &p.tokens[p.emitted..] {
        if t.span.start < t.span.end {
            p.b.token(t.kind, t.span.text(inner));
        }
    }
    if closed {
        p.b.token(T::RBrace, "}");
    }
    p.b.finish_node();
    let value_end = colon.map_or(u32::MAX, |c| c.start);
    let mut diags: Vec<Diagnostic> = (lexed.diagnostics.into_iter())
        .filter(|d| d.span.start < value_end)
        .collect();
    diags.extend(p.diagnostics);
    (p.b.finish(), diags)
}
