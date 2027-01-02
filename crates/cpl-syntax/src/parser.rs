//! The parser: recursive descent over the lossless tokens, building the
//! green tree directly. Trivia go between nodes, never at a node's edge.
//! Recovery is per construct (handbook/design/next/syntax.md): a token
//! that cannot start what a construct wants becomes an `Error` node, or a
//! zero-width `Missing` node when it belongs to an enclosing construct, and
//! each of those carries exactly one diagnostic.

mod choice;
mod expr;
mod foreign;
mod item;
mod nest;
mod pattern;
mod sig;
mod stmt;
mod types;

use crate::file::{NodeKind, SyntaxFile};
use crate::grammar::{contextual, Contextual};
use crate::lexer::lex;
use crate::token::{Token, TokenKind};
use crate::tree::{Checkpoint, GreenBuilder, GreenNode, SyntaxNode};
use cpl_diag::{codes, msgs, Code, Diagnostic, Span};
use nest::{Nest, MAX_NEST};
use TokenKind as T;

/// The tree of `src` read as one expression: a `File` holding the
/// expression and anything after it in an `Error` node. Total, like
/// [`crate::parse`].
pub fn parse_expr(src: &str) -> SyntaxFile {
    let lexed = lex(src);
    let tokens = lexed.lossless(src);
    let mut p = Parser::new(src, &tokens);
    p.b.start_node(NodeKind::File);
    p.expr();
    if !matches!(p.peek(), T::Eof | T::Newline) {
        p.error_here(codes::UNEXPECTED_TOKEN, "the end of the expression");
        p.start(NodeKind::Error);
        while !p.at(T::Eof) {
            p.bump();
        }
        p.finish();
    }
    while p.pos < p.tokens.len() {
        p.bump();
    }
    p.finish();
    let mut diagnostics = lexed.diagnostics;
    diagnostics.extend(p.diagnostics);
    SyntaxFile {
        root: SyntaxNode::new_root(p.b.finish()),
        diagnostics,
    }
}

/// The tree of `src` read as a run of statements, as a block's body is:
/// a `File` holding each statement. Total, like [`crate::parse`].
pub fn parse_stmts(src: &str) -> SyntaxFile {
    let lexed = lex(src);
    let tokens = lexed.lossless(src);
    let mut p = Parser::new(src, &tokens);
    p.b.start_node(NodeKind::File);
    p.stmts_until(T::Eof);
    // A `Dedent` the layout lexer balanced against no indent of ours.
    while p.at(T::Dedent) {
        p.start(NodeKind::Error);
        p.bump();
        p.finish();
        p.stmts_until(T::Eof);
    }
    while p.pos < p.tokens.len() {
        p.bump();
    }
    p.finish();
    let mut diagnostics = lexed.diagnostics;
    diagnostics.extend(p.diagnostics);
    SyntaxFile {
        root: SyntaxNode::new_root(p.b.finish()),
        diagnostics,
    }
}

/// One top-level item's tree, parsed apart from the rest of the file, so
/// an edit elsewhere leaves it alone: `tokens` are the item's lossless
/// tokens, the comment lines attached above it first. Total.
pub(crate) fn parse_item(src: &str, tokens: &[Token]) -> (GreenNode, Vec<Diagnostic>) {
    let mut p = Parser::new(src, tokens);
    p.b.start_node(NodeKind::Item);
    p.item();
    while p.eat(T::Newline) {}
    while p.at(T::Indent) {
        p.stmt();
        while p.eat(T::Newline) {}
    }
    if !p.at(T::Eof) {
        p.error_here(codes::UNEXPECTED_TOKEN, "the end of the item");
        p.start(NodeKind::Error);
        while !p.at(T::Eof) {
            p.bump();
        }
        p.finish();
    }
    while p.pos < p.tokens.len() {
        p.bump();
    }
    p.finish();
    (p.b.finish(), p.diagnostics)
}

/// Tokens that end the construct being read for every enclosing one: a
/// construct that meets one of these leaves it to its parent, with a
/// `Missing` child for what it lacked.
const CLOSERS: &[TokenKind] = &[
    T::RParen,
    T::RBracket,
    T::RBrace,
    T::Comma,
    T::Colon,
    T::Semi,
    T::Eq,
    T::FatArrow,
    T::Arrow,
    T::Newline,
    T::Indent,
    T::Dedent,
    T::Eof,
];

pub(crate) struct Parser<'t> {
    src: &'t str,
    tokens: &'t [Token],
    /// The indices of the tokens that are not trivia, so a lookahead reads its `n`th token
    /// without walking the ones before it: a scan ahead is linear in how far it reads.
    significant: Vec<usize>,
    /// Beside `significant`: where each opening bracket's group closes on its line, so asking
    /// at each of `n` nested brackets whether its group is a lambda's parameters reads no group
    /// twice.
    closes: Vec<Option<u32>>,
    /// `pos` and its place in `significant` ([`Parser::here`]).
    here: std::cell::Cell<(usize, usize)>,
    /// The next significant token; the trivia before it, from `emitted`,
    /// are not in the tree yet.
    pos: usize,
    emitted: usize,
    /// A `>>` closed an inner type-argument list; the enclosing one closes
    /// on the same token.
    half_gt: bool,
    /// An unindented line is being read as the preceding header's body.
    recovering_body: bool,
    /// Inside type arguments, where `>` closes the list.
    no_gt: bool,
    /// Inside a `let` condition's value, where `and` ends it (it is `,`).
    no_and: bool,
    /// How many expressions, patterns and types enclose the one being read ([`MAX_NEST`]).
    nest: u32,
    /// The outermost construct being read already said it nests too deep.
    said_too_deep: bool,
    b: GreenBuilder,
    diagnostics: Vec<Diagnostic>,
}

impl<'t> Parser<'t> {
    fn new(src: &'t str, tokens: &'t [Token]) -> Parser<'t> {
        let mut p = Parser {
            src,
            tokens,
            significant: (tokens.iter().enumerate())
                .filter(|(_, t)| !t.kind.is_trivia())
                .map(|(i, _)| i)
                .collect(),
            closes: Vec::new(),
            here: std::cell::Cell::new((usize::MAX, 0)),
            pos: 0,
            emitted: 0,
            half_gt: false,
            recovering_body: false,
            no_gt: false,
            no_and: false,
            nest: 0,
            said_too_deep: false,
            b: GreenBuilder::default(),
            diagnostics: Vec::new(),
        };
        p.closes = Parser::closes(&p.significant, tokens);
        p.skip_trivia();
        p
    }

    fn skip_trivia(&mut self) {
        while self
            .tokens
            .get(self.pos)
            .is_some_and(|t| t.kind.is_trivia())
        {
            self.pos += 1;
        }
    }

    /// Puts the trivia before the next token in the tree, outside any node
    /// about to start.
    fn flush(&mut self) {
        for t in &self.tokens[self.emitted..self.pos] {
            self.b.token(t.kind, t.span.text(self.src));
        }
        self.emitted = self.pos;
    }

    fn nth_index(&self, n: usize) -> Option<usize> {
        self.significant.get(self.here() + n).copied()
    }

    /// The next significant token's place in `significant`, found once per position: a scan
    /// ahead asks it for every token it reads.
    fn here(&self) -> usize {
        let (pos, here) = self.here.get();
        if pos == self.pos {
            return here;
        }
        let here = self.significant.partition_point(|&i| i < self.pos);
        self.here.set((self.pos, here));
        here
    }

    fn nth(&self, n: usize) -> TokenKind {
        self.nth_index(n).map_or(T::Eof, |i| self.tokens[i].kind)
    }

    fn peek(&self) -> TokenKind {
        self.nth(0)
    }

    fn at(&self, kind: TokenKind) -> bool {
        self.peek() == kind
    }

    fn text(&self) -> &'t str {
        self.tokens
            .get(self.pos)
            .map_or("", |t| t.span.text(self.src))
    }

    fn span(&self) -> Span {
        self.tokens
            .get(self.pos)
            .map_or(Span::point(self.src.len() as u32), |t| t.span)
    }

    /// Where what was wanted is missing: the token found, or, at a line's end, the point after
    /// the line's last token, so the diagnostic is on the construct and not past its comment.
    fn found_span(&self) -> Span {
        let ends = matches!(self.peek(), T::Newline | T::Dedent | T::Eof);
        match self.tokens[..self.pos.min(self.tokens.len())].last() {
            Some(t) if ends && !matches!(t.kind, T::Newline | T::Indent | T::Dedent) => {
                Span::point(t.span.end)
            }
            _ => self.span(),
        }
    }

    fn nth_span(&self, n: usize) -> Span {
        self.nth_index(n)
            .map_or(Span::point(self.src.len() as u32), |i| self.tokens[i].span)
    }

    /// True when the token `n` ahead starts where the one before it ends.
    fn glued(&self, n: usize) -> bool {
        match (self.nth_index(n.wrapping_sub(1)), self.nth_index(n)) {
            (Some(a), Some(b)) if n > 0 => self.tokens[a].span.end == self.tokens[b].span.start,
            _ => false,
        }
    }

    fn bump(&mut self) {
        let kind = self.peek();
        self.bump_as(kind);
    }

    /// Takes contextual `word`, read here as a keyword, into the tree as a `Word` token: the
    /// one way the parser reads a contextual word as a keyword.
    fn bump_word(&mut self, word: Contextual) {
        debug_assert_eq!(
            self.word(),
            Some(word),
            "bump_word not at `{}`",
            word.text()
        );
        self.bump_as(T::Word);
    }

    fn bump_as(&mut self, kind: TokenKind) {
        self.flush();
        if let Some(t) = self.tokens.get(self.pos) {
            self.b.token(kind, t.span.text(self.src));
            self.pos += 1;
            self.emitted = self.pos;
        }
        self.skip_trivia();
    }

    /// The contextual word the next token spells, if it is a name that spells one.
    fn word(&self) -> Option<Contextual> {
        self.nth_word(0)
    }

    /// The contextual word the token `n` ahead spells, if it is a name that spells one.
    fn nth_word(&self, n: usize) -> Option<Contextual> {
        (self.nth(n) == T::Ident)
            .then(|| contextual(self.nth_text(n)))
            .flatten()
    }

    fn nth_text(&self, n: usize) -> &'t str {
        self.nth_index(n)
            .map_or("", |i| self.tokens[i].span.text(self.src))
    }

    fn eat(&mut self, kind: TokenKind) -> bool {
        let hit = self.at(kind);
        if hit {
            self.bump();
        }
        hit
    }

    fn start(&mut self, kind: NodeKind) {
        self.flush();
        self.b.start_node(kind);
    }

    fn checkpoint(&mut self) -> Checkpoint {
        self.flush();
        self.b.checkpoint()
    }

    fn start_at(&mut self, at: Checkpoint, kind: NodeKind) {
        self.b.start_node_at(at, kind);
    }

    fn finish(&mut self) {
        self.b.finish_node();
    }

    /// split_items keeps the next statement with an unindented header.
    /// Keep its bindings in scope and diagnose a run of such headers once.
    fn recover_body(&mut self) {
        self.bump();
        let nested = std::mem::replace(&mut self.recovering_body, true);
        if !nested {
            self.diagnostics
                .push(msgs::stmt::EXPECTED_BLOCK_AFTER.error(self.span(), &[&"`:`"]));
        }
        self.nested(Nest::Expr, Self::stmt);
        self.recovering_body = nested;
    }

    /// Consume the extra word so the condition still parses as an elif clause.
    fn recover_else_if(&mut self) -> bool {
        if !self.at(T::Else) || self.nth(1) != T::If {
            return false;
        }
        let at = Span::new(self.span().start, self.nth_span(1).end);
        self.diagnostics
            .push(msgs::syntax::ELSE_IF.error(at, &[]).with_fix(
                cpl_diag::habits::REPLACE_WITH.say(&[&"elif"]),
                at,
                "elif",
            ));
        self.bump();
        true
    }

    fn error_here(&mut self, code: Code, wanted: &str) {
        // The lexer reported each unreadable token already; that is the one cause here.
        if self.peek() == T::Error {
            return;
        }
        // A zero-width closer is one the lexer made for a bracket it said was never closed; what
        // is wanted at it or right after it is that bracket's.
        let made = |t: &Token| {
            matches!(t.kind, T::RParen | T::RBracket | T::RBrace) && t.span.start == t.span.end
        };
        let last = self.tokens[..self.pos.min(self.tokens.len())].last();
        if self.tokens.get(self.pos).is_some_and(made) || last.is_some_and(made) {
            return;
        }
        // A second want at the same place, with nothing read between, has the same cause.
        let at = self.found_span();
        if self.diagnostics.last().is_some_and(|d| d.span == at) {
            return;
        }
        let mut diag = msgs::syntax::EXPECTED_FOUND.error(at, &[&wanted, &self.peek().describe()]);
        diag.code = code;
        self.diagnostics.push(diag);
    }

    /// What a construct wanted is not here: a `Missing` node when the token
    /// belongs to an enclosing construct, else an `Error` node holding it.
    /// One diagnostic either way.
    fn recover(&mut self, code: Code, wanted: &str) {
        self.recover_as(NodeKind::Missing, code, wanted);
    }

    /// As `recover`, with `missing` the node when nothing is written.
    fn recover_as(&mut self, missing: NodeKind, code: Code, wanted: &str) {
        self.error_here(code, wanted);
        if CLOSERS.contains(&self.peek()) || self.peek().starts_statement() {
            self.start(missing);
        } else {
            self.start(NodeKind::Error);
            self.bump();
        }
        self.finish();
    }

    /// The name after the `.` ending at `dot`. A `.` that ends its line takes no name from the
    /// next, even inside brackets: that is a member being typed (R01.2.2).
    fn field_name(&mut self, dot: u32) {
        const WANT: &str = "a field name after `.`";
        let gap = self.src.get(dot as usize..self.span().start as usize);
        if gap.is_some_and(|g| g.contains('\n')) {
            let found = T::Newline.describe();
            let mut diag = msgs::syntax::EXPECTED_FOUND.error(Span::point(dot), &[&WANT, &found]);
            diag.code = codes::EXPECTED_TOKEN;
            self.diagnostics.push(diag);
            // Before the line break's trivia, so the hole sits right after the `.`.
            self.b.start_node(NodeKind::Missing);
            self.b.finish_node();
        } else if matches!(
            self.peek(),
            T::Ident | T::Int | T::In | T::Type | T::Domain | T::Use
        ) {
            self.bump();
        } else {
            self.recover(codes::EXPECTED_TOKEN, WANT);
        }
    }

    /// `kind`, or a `Missing` node and one diagnostic.
    fn want(&mut self, kind: TokenKind, wanted: &str) -> bool {
        if self.eat(kind) {
            return true;
        }
        self.error_here(codes::EXPECTED_TOKEN, wanted);
        self.start(NodeKind::Missing);
        self.finish();
        false
    }

    /// `open item, item, ... close` as a `node`. An element that fails
    /// ends at the next `,` or `close`, and the elements after it parse as
    /// usual.
    fn list(
        &mut self,
        node: NodeKind,
        close: TokenKind,
        what: &str,
        mut item: impl FnMut(&mut Self),
    ) {
        let outer_and = std::mem::replace(&mut self.no_and, false);
        self.start(node);
        self.bump();
        while !self.at(close) && !matches!(self.peek(), T::Eof | T::Dedent | T::Newline) {
            let before = self.pos;
            item(self);
            if self.pos == before && !self.at(T::Comma) && !self.at(close) {
                self.start(NodeKind::Error);
                while !matches!(self.peek(), T::Comma | T::Eof | T::Dedent | T::Newline)
                    && !self.at(close)
                {
                    self.bump();
                }
                self.finish();
            }
            if !self.eat(T::Comma) {
                break;
            }
        }
        let closer = close.describe();
        self.want(close, &format!("{closer} to close {what}"));
        self.finish();
        self.no_and = outer_and;
    }
}
#[cfg(test)]
mod line_tests;
#[cfg(test)]
mod nest_tests;
#[cfg(test)]
// The tests read fixture files; stage purity binds the library, not its tests.
#[allow(clippy::disallowed_methods)]
mod tests;
#[cfg(test)]
mod word_tests;
