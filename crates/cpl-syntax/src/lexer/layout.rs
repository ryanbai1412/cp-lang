//! Layout: where a line ends, and the `Indent` and `Dedent` tokens its indentation makes.

use super::{LayoutBlock, Lexer};
use crate::token::TokenKind;
use cpl_diag::Span;

impl Lexer<'_> {
    /// Ends the current logical line, if it had any tokens.
    pub(super) fn end_line(&mut self, at: usize) {
        match self.last_kind() {
            None | Some(TokenKind::Newline | TokenKind::Indent | TokenKind::Dedent) => {}
            _ => self.push_empty(TokenKind::Newline, at),
        }
    }

    /// Measures the indentation of the line starting at `self.pos`.
    /// Returns `None` for a blank or comment-only line.
    pub(super) fn measure_indent(&mut self) -> Option<u32> {
        let start = self.pos;
        let mut width = 0u32;
        let mut tab = false;
        loop {
            match self.peek() {
                b' ' => width += 1,
                // A tab is reported, then counted as four spaces so the rest
                // of the file keeps its shape.
                b'\t' => {
                    width += 4;
                    tab = true;
                }
                _ => break,
            }
            self.pos += 1;
        }
        let blank = match self.peek() {
            b'\n' | b'\r' | 0 => true,
            b'/' => self.peek_at(1) == b'/',
            _ => false,
        };
        if blank && !(self.peek() == 0 && self.pos < self.bytes.len()) {
            return None;
        }
        if tab {
            self.tab_lines
                .push(Span::new(start as u32, self.pos as u32));
        }
        match self.c_main {
            Some((indent, close, _)) if start < close => Some(width.saturating_sub(indent)),
            _ => Some(width),
        }
    }

    /// Continues a logical line after a trailing binary operator outside
    /// brackets when the next non-blank line is more indented than the
    /// current block, or at the same indent after `and`/`or` when it does
    /// not start a statement keyword. A same-indent line after arithmetic
    /// operators (e.g. a half-typed `let b = x +` before `a + b`) still ends
    /// the statement so it reports one local error.
    pub(super) fn operator_continuation_line(&mut self, at: usize) {
        let saved = self.pos;
        let Some(width) = self.measure_indent() else {
            return;
        };
        let top = self.indents.top();
        let same_indent_logical = width == top
            && matches!(self.last_kind(), Some(TokenKind::And | TokenKind::Or))
            && !self.starts_statement_keyword();
        if width <= top && !same_indent_logical {
            self.end_line(at);
            self.pos = saved;
            self.line_start();
        }
    }

    /// R01.2.4: a line indented deeper than the logical line above, which
    /// does not end in `:`, continues it when it starts with `.`, `??`,
    /// `and`, `or` or a binary operator. Leaves `pos` after the indentation
    /// when it continues, and where it was otherwise.
    pub(super) fn leading_operator_continues(&mut self) -> bool {
        use TokenKind::*;
        if matches!(
            self.last_kind(),
            Option::None | Some(Colon | Eq | FatArrow | Newline | Indent | Dedent)
        ) {
            return false;
        }
        let (saved, tabs, comments) = (self.pos, self.tab_lines.len(), self.out.comments.len());
        // Blank and comment-only lines in between are skipped, as in a block.
        let continues = loop {
            if let Some(width) = self.measure_indent() {
                break width > self.stmt_indent && self.line_starts_operator();
            }
            if self.pos >= self.bytes.len() {
                break false;
            }
            if self.peek() == b'/' {
                self.comment();
            }
            while self.pos < self.bytes.len() && self.peek() != b'\n' {
                self.pos += 1;
            }
            self.pos += 1;
        };
        if !continues {
            self.pos = saved;
            self.tab_lines.truncate(tabs);
            self.out.comments.truncate(comments);
        }
        continues
    }

    pub(super) fn line_starts_operator(&self) -> bool {
        let at = |i: usize| self.peek_at(i);
        let word = |w: &str| {
            self.src[self.pos..].starts_with(w)
                && !at(w.len()).is_ascii_alphanumeric()
                && at(w.len()) != b'_'
        };
        match (at(0), at(1)) {
            (b'.', b) => b != b'.' && !b.is_ascii_digit(),
            (b'?', b'?') => true,
            (b'-', b'>') | (b'=', b'>') => false,
            (b'=', b'=') | (b'!', b'=') => true,
            (b'+' | b'-' | b'*' | b'/' | b'%' | b'&' | b'|' | b'^' | b'<' | b'>', _) => true,
            _ => word("and") || word("or"),
        }
    }

    pub(super) fn starts_statement_keyword(&self) -> bool {
        let rest = &self.bytes[self.pos..];
        let first = rest.first().copied().unwrap_or(0);
        if first == b'@' {
            return true;
        }
        if !(first.is_ascii_alphabetic() || first == b'_') {
            return false;
        }
        let word_len = rest
            .iter()
            .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
            .count();
        let word = &self.src[self.pos..self.pos + word_len];
        matches!(
            TokenKind::keyword(word),
            Some(k) if k.starts_statement() || matches!(k, TokenKind::If | TokenKind::Elif | TokenKind::Else | TokenKind::Match)
        )
    }

    /// Handles the start of a line outside brackets: emits `Indent` or
    /// `Dedent` tokens for the change in indentation.
    pub(super) fn line_start(&mut self) {
        let start = self.pos;
        let Some(width) = self.measure_indent() else {
            return;
        };
        self.line_indent = width;
        self.stmt_indent = width;
        let top = self.indents.top();
        if width > top {
            self.indents.push(width);
            self.push_empty(TokenKind::Indent, self.pos);
        } else if width < top {
            while self.indents.top() > width && self.indents.parent() >= width {
                self.indents.pop();
                self.push_dedent();
            }
            let block = self.indents.top();
            if block != width {
                // The line sits between two levels: it is still indented past the inner
                // block's header, so it stays in that block, and so do the lines after it
                // at its indent (one over-indented first line must not split a block).
                let levels: Vec<String> = self.indents.iter().map(|w| w.to_string()).collect();
                let span = Span::new(start as u32, self.pos as u32);
                let fix_to = " ".repeat(block as usize);
                self.out.diagnostics.push(
                    cpl_diag::msgs::lexer::INDENT_MATCHES_NO_BLOCK
                        .error(span, &[&width, &levels.join(" or ")])
                        .with_help(format!("indent it {block} spaces to continue its block"))
                        .with_fix(format!("indent {block} spaces"), span, fix_to),
                );
                self.indents.relevel(width);
                // Which block the line belongs to is a guess, so what it
                // says about names in scope is not reported.
                let line_end = self.src[self.pos..]
                    .find('\n')
                    .map_or(self.src.len(), |n| self.pos + n);
                self.out
                    .poisoned
                    .push(Span::new(self.pos as u32, line_end as u32));
            }
        }
    }

    /// True when the current line (since the last line break or bracket/comma)
    /// contains a block-header keyword (`match`, `if`, `else`, `for`, `while`)
    /// so a trailing `:` inside brackets opens an indented layout block rather
    /// than a named argument (`by:`) or map entry (`k:`).
    pub(super) fn line_opens_bracket_block(&self) -> bool {
        use TokenKind::*;
        let mut depth = 0usize;
        for tok in self.out.tokens.iter().rev().skip(1) {
            match tok.kind {
                RParen | RBracket | RBrace => depth += 1,
                LParen | LBracket | LBrace if depth > 0 => depth -= 1,
                LParen | LBracket | LBrace | Comma | Newline | Indent | Dedent => break,
                Match | If | Else | Elif | For | While if depth == 0 => return true,
                _ => {}
            }
        }
        false
    }

    /// Handles a newline inside an indented block that lives within brackets
    /// (such as `xs.sort(by: x =>\n    ...\n)`).
    pub(super) fn layout_block_line(&mut self, at: usize, blk: LayoutBlock) {
        self.end_line(at);
        let line_start = self.pos;
        let Some(width) = self.measure_indent() else {
            return;
        };
        if width <= blk.base_indent {
            while self.indents.len() > blk.indent_depth {
                self.indents.pop();
                self.push_empty(TokenKind::Dedent, self.pos);
            }
            self.layout_blocks.pop();
            self.line_indent = width;
            self.stmt_indent = width;
            if let Some(depth) = self.unclosed_depth(width) {
                let close_at = self
                    .out
                    .tokens
                    .last()
                    .map_or(line_start, |t| t.span.end as usize);
                self.close_unclosed(depth, close_at, line_start);
                self.end_line(close_at);
                self.pos = line_start;
                self.line_start();
            }
            return;
        }
        self.line_indent = width;
        self.stmt_indent = width;
        let top = self.indents.top();
        if width > top {
            self.indents.push(width);
            self.push_empty(TokenKind::Indent, self.pos);
        } else if width < top {
            while self.indents.len() > blk.indent_depth + 1 && self.indents.top() > width {
                self.indents.pop();
                self.push_dedent();
            }
        }
    }

    pub(super) fn rest_of_line_blank(&self, mut i: usize) -> bool {
        while i < self.bytes.len() {
            match self.bytes[i] {
                b' ' | b'\t' | b'\r' => i += 1,
                b'\n' => return true,
                b'/' if self.bytes.get(i + 1) == Some(&b'/') => return true,
                _ => return false,
            }
        }
        true
    }

    pub(super) fn close_layout_blocks(&mut self, min_opener_depth: usize, at: usize) {
        while let Some(blk) = self
            .layout_blocks
            .pop_if(|b| b.opener_depth >= min_opener_depth)
        {
            self.end_line(at);
            while self.indents.len() > blk.indent_depth {
                self.indents.pop();
                self.push_empty(TokenKind::Dedent, at);
            }
        }
    }

    /// Handles the start of a line inside brackets. Newlines there don't end
    /// statements, unless the line shows the bracket was never closed.
    pub(super) fn continuation_line(&mut self) {
        let line_start = self.pos;
        let Some(width) = self.measure_indent() else {
            return;
        };
        let Some(depth) = self.unclosed_depth(width) else {
            self.line_indent = width;
            return;
        };
        // Still inside an outer bracket the line continues the outer list:
        // `f(\n  g(a,\n  b)` closes `g(a)` before its `,`.
        let comma = match self.out.tokens.last() {
            Some(t) if depth > 0 && t.kind == TokenKind::Comma => self.out.tokens.pop(),
            _ => Option::None,
        };
        // Close at the end of the last line that had tokens.
        let close_at = match &comma {
            Some(c) => c.span.start as usize,
            None => self
                .out
                .tokens
                .last()
                .map_or(line_start, |t| t.span.end as usize),
        };
        self.close_unclosed(depth, close_at, line_start);
        if depth > 0 {
            self.out.tokens.extend(comma);
            self.line_indent = width;
            return;
        }
        self.end_line(close_at);
        self.pos = line_start;
        self.line_start();
    }

    /// If a line indented `width` spaces can't be a continuation of the open
    /// brackets, returns how many of them stay open.
    ///
    /// A continuation line is indented past the line that opened the
    /// bracket, or starts with a closer. A line that is not, and that starts
    /// with a name or a statement keyword, begins a new statement: the
    /// bracket was left open. (A line starting with a literal or an operator
    /// is left alone, so `[\n1, 2\n]` still reads as one list.)
    pub(super) fn unclosed_depth(&self, width: u32) -> Option<usize> {
        let keep = self
            .openers
            .iter()
            .take_while(|o| o.line_indent < width)
            .count();
        if keep == self.openers.len() {
            // `return` never continues a list (`while` labels a parameter): each bracket its
            // block did not open was left open (`fn add(a: Int, b: List<` over a body).
            let block = self.layout_blocks.last().map_or(0, |b| b.opener_depth);
            let word = self.src[self.pos..]
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .next();
            return (block < keep && word == Some("return")).then_some(block);
        }
        let rest = &self.bytes[self.pos..];
        let word_len = rest
            .iter()
            .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
            .count();
        let first = rest.first().copied().unwrap_or(0);
        let starts_statement = if first == b'@' {
            true
        } else if first.is_ascii_alphabetic() || first == b'_' {
            let word = &self.src[self.pos..self.pos + word_len];
            match TokenKind::keyword(word) {
                Some(kind) => kind.starts_statement(),
                None => true,
            }
        } else {
            false
        };
        // A raw string `r"..."` starts with a letter but is a literal.
        let raw_string = first == b'r' && word_len == 1 && rest.get(1) == Some(&b'"');
        (starts_statement && !raw_string).then_some(keep)
    }

    /// A `Dedent` that a line's indent closes, put before the blank and comment lines above that
    /// line: they lie between the blocks, so an item keeps no blank line after its
    /// body and one added between two items changes neither (P1).
    pub(super) fn push_dedent(&mut self) {
        let at = match self.out.tokens.last() {
            Some(t) if t.kind == TokenKind::Dedent => t.span.start as usize,
            Some(t) => {
                let end = t.span.end as usize;
                (self.bytes[end..self.pos].iter())
                    .position(|&b| b == b'\n')
                    .map_or(self.pos, |n| end + n + 1)
            }
            None => self.pos,
        };
        self.push_empty(TokenKind::Dedent, at);
    }
}
