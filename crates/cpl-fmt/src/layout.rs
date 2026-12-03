//! Turns tokens and comments back into text.
//!
//! The work is done one logical line at a time. A logical line is what the
//! lexer puts between two `Newline` tokens: one statement or block header,
//! however many physical lines its brackets span. Each is written on one
//! line when it fits; when it does not, its longest bracket is opened up,
//! one element per line, and the same rule is applied to each element.

use crate::spacing::{self, Role};
use crate::{Comment, Style, Tok};
use cpl_syntax::{Lexed, TokenKind as K};

/// A bracket with no commas in it is opened up only when what it holds is
/// at least this wide.
/// The widest element a filled list packs with others on a line.
const SHORT_ELEMENT: usize = 8;
const MIN_BREAK_WIDTH: usize = 30;

/// A token, or a bracket pair and what is inside it.
enum Node {
    Tok(usize),
    Group {
        open: usize,
        items: Vec<Node>,
        close: usize,
    },
}

/// One line of output, before trailing comments are lined up.
struct OutLine {
    indent: usize,
    code: String,
    comment: Option<String>,
    blank_before: bool,
}

/// With `chains` off, a long line breaks only inside its brackets.
pub(crate) fn render(src: &str, lexed: &Lexed, style: &Style, chains: bool) -> String {
    let indent = style.indent;
    let lines = logical_lines(src, lexed);
    let mut out: Vec<OutLine> = Vec::new();
    // Source column of the open block at each depth, to place a comment
    // that sits between a block and what follows it.
    let mut widths: Vec<u32> = vec![0];
    let mut prev_depth = 0usize;
    for line in &lines {
        for comment in &line.leading {
            let depth = comment_depth(comment.col, line.depth, prev_depth, &widths);
            out.push(OutLine {
                indent: depth * indent,
                code: String::new(),
                comment: Some(comment.text.trim_end().to_string()),
                blank_before: comment.blank_before,
            });
        }
        if line.toks.is_empty() {
            continue;
        }
        widths.truncate(line.depth + 1);
        while widths.len() <= line.depth {
            widths.push(line.col);
        }
        widths[line.depth] = line.col;
        prev_depth = line.depth;

        let roles = spacing::roles(&line.toks);
        let mut emitter = Emitter {
            toks: &line.toks,
            roles: &roles,
            done: &mut out,
            line: OutLine {
                indent: line.depth * indent,
                code: String::new(),
                comment: None,
                blank_before: line.blank_before,
            },
            base_indent: line.depth * indent,
            cont: line.depth * indent,
            indent,
            width: style.line_width,
            hang: if line.toks.last().is_some_and(|t| t.kind == K::Colon)
                || line
                    .toks
                    .first()
                    .is_some_and(|t| matches!(t.kind, K::If | K::Elif | K::While))
            {
                2 * indent
            } else {
                indent
            },
            chains,
            nest: 0,
            pending: None,
            tail: 0,
            at_line_start: true,
            prev: None,
        };
        let nodes = tree(&line.toks);
        emitter.seq(&nodes, line.depth * indent);
        emitter.flush_pending();
        emitter.finish(line.trailing);
    }
    align_comments(&mut out, style.line_width);

    let mut text = String::with_capacity(src.len() + src.len() / 8);
    for (i, line) in out.iter().enumerate() {
        if line.blank_before && i > 0 {
            text.push('\n');
        }
        let start = text.len();
        text.extend(std::iter::repeat_n(' ', line.indent));
        text.push_str(&line.code);
        if let Some(comment) = &line.comment {
            text.push_str(comment);
        }
        debug_assert!(!text[start..].ends_with(' '));
        text.push('\n');
    }
    text
}

/// The depth an own-line comment is written at. Between two lines of the
/// same block it follows them; after the last line of a block it stays in
/// the innermost block it was indented into.
fn comment_depth(col: u32, next_depth: usize, prev_depth: usize, widths: &[u32]) -> usize {
    if next_depth >= prev_depth {
        return next_depth;
    }
    (next_depth..=prev_depth.min(widths.len() - 1))
        .rev()
        .find(|&d| widths[d] <= col)
        .unwrap_or(next_depth)
        .max(next_depth)
}

/// Lines up the trailing comments of consecutive lines at the column that
/// keeps the most of them within `width`; the rest keep two spaces.
fn align_comments(out: &mut [OutLine], width: usize) {
    let has_both = |l: &OutLine| !l.code.is_empty() && l.comment.is_some();
    let end = |l: &OutLine| l.indent + l.code.len() + 2;
    let mut i = 0;
    while i < out.len() {
        if !has_both(&out[i]) {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < out.len() && has_both(&out[j]) && !out[j].blank_before {
            j += 1;
        }
        let group = &mut out[i..j];
        // A line whose comment is past the width even unaligned may still
        // set the column.
        let joins = |l: &OutLine, column: usize| {
            let len = l.comment.as_ref().map_or(0, |c| c.chars().count());
            end(l) == column || end(l) < column && column + len <= width
        };
        let mut best = (0, 0);
        for l in group.iter() {
            let c = end(l);
            best = best.max((group.iter().filter(|l| joins(l, c)).count(), c));
        }
        for line in group {
            let pad = if joins(line, best.1) {
                best.1 + 2 - end(line)
            } else {
                2
            };
            line.code.extend(std::iter::repeat_n(' ', pad));
        }
        i = j;
    }
}

struct Line<'a> {
    depth: usize,
    /// Source column of the first token.
    col: u32,
    blank_before: bool,
    /// Comments on their own lines before the first token.
    leading: Vec<Comment<'a>>,
    toks: Vec<Tok<'a>>,
    /// The comment after the last token.
    trailing: Option<&'a str>,
}

/// Splits the file into logical lines and hands each comment to the token
/// it belongs with.
fn logical_lines<'a>(src: &'a str, lexed: &Lexed) -> Vec<Line<'a>> {
    let bytes = src.as_bytes();
    let column = |at: usize| (at - src[..at].rfind('\n').map_or(0, |n| n + 1)) as u32;
    // Line breaks between two offsets.
    let breaks = |from: usize, to: usize| bytes[from..to].iter().filter(|b| **b == b'\n').count();

    let mut lines: Vec<Line<'a>> = Vec::new();
    let mut current: Option<Line<'a>> = None;
    let mut depth = 0usize;
    // Per open bracket: where its last source line started in the logical line
    // it is in (line, token), and a layout block opened in it (`(if c:` ...
    // `else:`): the header's token depth and printed depth, which the block's
    // lines indent from.
    let mut brackets: Vec<[Option<(usize, usize)>; 2]> = Vec::new();
    let mut comments = lexed.comments.iter().peekable();
    // End of the last token or comment seen, and whether a token came last
    // on its line (so a comment after it trails it).
    let mut last_end = 0usize;
    let mut last_tok_end: Option<usize> = None;

    for (at, tok) in lexed.tokens.iter().enumerate() {
        match tok.kind {
            K::Indent => {
                if let Some([split, block @ None]) = brackets.last_mut() {
                    // A header that starts its own source line inside the bracket
                    // (`let v = {` / `if c:`) becomes a line one deeper.
                    if let Some((n, at)) = split.filter(|s| s.0 + 1 == lines.len()) {
                        let line = &mut lines[n];
                        let toks = line.toks.split_off(at);
                        let tail = Line {
                            depth: line.depth + 1,
                            col: toks[0].col,
                            blank_before: false,
                            leading: Vec::new(),
                            toks,
                            trailing: None,
                        };
                        lines.push(tail);
                    }
                    *block = Some((depth, lines.last().map_or(depth, |l| l.depth)));
                }
                depth += 1;
                continue;
            }
            K::Dedent => {
                depth = depth.saturating_sub(1);
                continue;
            }
            K::Newline => {
                lines.extend(current.take());
                continue;
            }
            _ => {}
        }
        let start = tok.span.start as usize;
        let mut leading: Vec<Comment<'a>> = Vec::new();
        while let Some(span) = comments.peek().filter(|c| (c.start as usize) < start) {
            let (from, to) = (span.start as usize, span.end as usize);
            let text = &src[from..to];
            let trails = last_tok_end.is_some_and(|end| breaks(end, from) == 0);
            // The token it trails is the last one pushed: in the current
            // line, or closing the line before.
            let owner = match current.as_mut() {
                Some(line) => line.toks.last_mut(),
                None => lines.last_mut().and_then(|l| l.toks.last_mut()),
            }
            .filter(|_| trails);
            if let Some(owner) = owner {
                owner.trailing = Some(text);
            } else {
                leading.push(Comment {
                    text,
                    col: column(from),
                    blank_before: breaks(last_end, from) >= 2,
                });
            }
            last_end = to;
            last_tok_end = None;
            comments.next();
        }
        if tok.kind == K::Eof {
            if !leading.is_empty() {
                lines.push(Line {
                    depth: 0,
                    col: 0,
                    blank_before: false,
                    leading,
                    toks: Vec::new(),
                    trailing: None,
                });
            }
            break;
        }
        let blank_before = breaks(last_end, start) >= 2;
        let entry = Tok {
            kind: tok.kind,
            text: tok.span.text(src),
            space_before: start > last_end || last_tok_end.is_none(),
            col: column(start),
            line_start: breaks(last_end, start) > 0,
            leading: Vec::new(),
            trailing: None,
        };
        if let (Some(line), Some([split, _]), true) =
            (current.as_ref(), brackets.last_mut(), entry.line_start)
        {
            *split = Some((lines.len(), line.toks.len()));
        }
        // A closer on its own source line, of a bracket that holds a block
        // (`let v = {` ... `n * 2` / `}`), stays on its own line.
        if entry.line_start
            && matches!(entry.kind, K::RParen | K::RBracket | K::RBrace)
            && matches!(brackets.last(), Some([_, Some(_)]))
        {
            lines.extend(current.take());
        }
        match current.as_mut() {
            Some(line) => {
                line.toks.push(Tok { leading, ..entry });
            }
            None if entry.kind == K::Comma
                && !brackets.is_empty()
                && !lines.is_empty()
                && lexed.tokens.get(at + 1).is_some_and(|next| {
                    matches!(next.kind, K::RParen | K::RBracket | K::RBrace | K::Newline)
                }) =>
            {
                // A trailing comma that closed a bracketed layout block (`=>\n    ...,\n`)
                // stays attached to the preceding line so re-lexing emits the same Dedent before `,`.
                if let Some(prev) = lines.last_mut() {
                    prev.toks.push(Tok { leading, ..entry });
                }
            }
            None => {
                let starts_closer =
                    matches!(entry.kind, K::RParen | K::RBracket | K::RBrace | K::Comma);
                let line_depth = if let (Some(&[_, Some((at, printed))]), false) =
                    (brackets.last(), starts_closer)
                {
                    // The block's body hangs one step past each open bracket,
                    // as a body in brackets always has; its header's level
                    // (`else:`) stays at the header.
                    match depth.checked_sub(at) {
                        Some(d) if d > 0 => printed.max(brackets.len() - 1) + d,
                        _ => printed,
                    }
                } else if !brackets.is_empty() && !starts_closer {
                    depth.max(brackets.len())
                } else {
                    depth
                };
                current = Some(Line {
                    depth: line_depth,
                    col: entry.col,
                    blank_before,
                    leading,
                    toks: vec![entry],
                    trailing: None,
                });
            }
        }
        match tok.kind {
            K::LParen | K::LBracket | K::LBrace => brackets.push([None, None]),
            K::RParen | K::RBracket | K::RBrace => {
                brackets.pop();
            }
            _ => {}
        }
        last_end = tok.span.end as usize;
        last_tok_end = Some(last_end);
    }
    lines.extend(current.take());
    for line in &mut lines {
        if let Some(last) = line.toks.last_mut() {
            line.trailing = last.trailing.take();
        }
    }
    lines
}

/// Pairs up the brackets of one logical line.
fn tree(toks: &[Tok]) -> Vec<Node> {
    fn closer_of(kind: K) -> K {
        match kind {
            K::LParen => K::RParen,
            K::LBracket => K::RBracket,
            _ => K::RBrace,
        }
    }
    // Each open bracket and the nodes collected before it.
    let mut stack: Vec<(usize, Vec<Node>)> = Vec::new();
    let mut nodes: Vec<Node> = Vec::new();
    for (i, tok) in toks.iter().enumerate() {
        match tok.kind {
            K::LParen | K::LBracket | K::LBrace => {
                stack.push((i, std::mem::take(&mut nodes)));
            }
            K::RParen | K::RBracket | K::RBrace
                if let Some((open, outer)) =
                    stack.pop_if(|(open, _)| closer_of(toks[*open].kind) == tok.kind) =>
            {
                let items = std::mem::replace(&mut nodes, outer);
                nodes.push(Node::Group {
                    open,
                    items,
                    close: i,
                });
            }
            // A closer with nothing to close is the parser's to report.
            _ => nodes.push(Node::Tok(i)),
        }
    }
    // The lexer closes every bracket it opens, so nothing is left open.
    while let Some((open, mut outer)) = stack.pop() {
        outer.push(Node::Tok(open));
        outer.append(&mut nodes);
        nodes = outer;
    }
    nodes
}

struct Emitter<'a, 'b> {
    toks: &'a [Tok<'b>],
    roles: &'a [Role],
    /// The lines finished before `line`.
    done: &'a mut Vec<OutLine>,
    /// The line being written.
    line: OutLine,
    /// Base indentation of the logical line (outside any brackets).
    base_indent: usize,
    /// Indentation of a line started in the middle of an element.
    cont: usize,
    /// Spaces per level.
    indent: usize,
    /// The column limit.
    width: usize,
    /// How much deeper a line continued after an operator starts: two
    /// levels in a block header, so it stands apart from the body.
    hang: usize,
    /// Whether a long operator chain may break after its operators.
    chains: bool,
    /// How many brackets the sequence being laid out is in.
    nest: usize,
    /// A trailing comment waiting for the comma that may follow its token.
    pending: Option<&'b str>,
    /// Columns written right after the sequence being laid out, on its
    /// last line: the trailing comma `broken` adds.
    tail: usize,
    at_line_start: bool,
    prev: Option<usize>,
}

impl<'a, 'b> Emitter<'a, 'b> {
    fn continuation_indent(&self) -> usize {
        if self.cont == self.base_indent
            && self
                .prev
                .is_some_and(|p| self.toks[p].kind.continues_line())
        {
            self.cont + self.indent
        } else {
            self.cont
        }
    }
    fn start_line(&mut self, indent: usize, blank_before: bool) {
        self.at_line_start = true;
        // A line started and never written to is started again.
        if self.prev.is_some() && self.line.code.is_empty() && self.line.comment.is_none() {
            self.line.indent = indent;
            return;
        }
        self.push_line(OutLine {
            indent,
            code: String::new(),
            comment: None,
            blank_before,
        });
        self.at_line_start = true;
    }

    fn push_line(&mut self, line: OutLine) {
        self.done.push(std::mem::replace(&mut self.line, line));
    }

    /// Ends the logical line, with the comment that trails it.
    fn finish(mut self, trailing: Option<&str>) {
        if let Some(comment) = trailing {
            self.line.comment = Some(comment.trim_end().to_string());
        }
        self.done.push(self.line);
    }

    fn column(&self) -> usize {
        self.line.indent + self.line.code.len()
    }

    fn flush_pending(&mut self) -> bool {
        match self.pending.take() {
            Some(comment) => {
                self.line.comment = Some(comment.trim_end().to_string());
                true
            }
            None => false,
        }
    }

    fn comment_line(&mut self, indent: usize, comment: &Comment) {
        if self.at_line_start && self.line.comment.is_none() {
            // Reuse the empty line that was just started.
            self.line.indent = indent;
            self.line.comment = Some(comment.text.trim_end().to_string());
        } else {
            self.push_line(OutLine {
                indent,
                code: String::new(),
                comment: Some(comment.text.trim_end().to_string()),
                blank_before: false,
            });
        }
    }

    /// Writes one token, with the comments attached to it.
    fn tok(&mut self, i: usize) {
        let tok = &self.toks[i];
        if tok.kind == K::Comma && self.pending.is_some() {
            // `a  // why` then `,`: the comma goes before the comment.
            self.line.code.push(',');
            self.prev = Some(i);
            self.flush_pending();
            self.start_line(self.cont, false);
            if let Some(comment) = tok.trailing {
                self.pending = Some(comment);
            }
            return;
        }
        if self.flush_pending() {
            self.start_line(self.continuation_indent(), false);
        }
        if !tok.leading.is_empty() && self.prev.is_some() {
            // Outside brackets the line after the comments continues the
            // statement only when it is deeper (R01.2.4).
            let ind = self
                .continuation_indent()
                .max(self.base_indent + self.indent);
            for comment in &tok.leading {
                self.comment_line(ind, comment);
            }
            self.start_line(ind, false);
        }
        if !self.at_line_start {
            if let Some(p) = self.prev {
                if spacing::space_between(&self.toks[p], self.roles[p], tok, self.roles[i]) {
                    self.line.code.push(' ');
                }
            }
        }
        self.line.code.push_str(tok.text);
        self.at_line_start = false;
        self.prev = Some(i);
        if let Some(comment) = tok.trailing {
            self.pending = Some(comment);
        }
    }

    fn has_comment(&self, i: usize) -> bool {
        // Only tokens inside a bracket are asked about, so `i` is never
        // the line's first token, whose leading comments are the line's own.
        let tok = &self.toks[i];
        !tok.leading.is_empty() || tok.trailing.is_some()
    }

    /// A bracket with a comment inside cannot be written on one line.
    fn must_break(&self, node: &Node) -> bool {
        match node {
            Node::Tok(_) => false,
            Node::Group { open, items, close } => {
                self.toks[*open].trailing.is_some()
                    || !self.toks[*close].leading.is_empty()
                    || items.iter().any(|n| self.holds_comment(n))
            }
        }
    }

    fn holds_comment(&self, node: &Node) -> bool {
        match node {
            Node::Tok(i) => self.has_comment(*i),
            Node::Group { open, items, close } => {
                self.has_comment(*open)
                    || self.has_comment(*close)
                    || items.iter().any(|n| self.holds_comment(n))
            }
        }
    }

    /// Width of `nodes` written on one line, after the token `prev`.
    fn flat_width(&self, nodes: &[Node], prev: &mut Option<usize>) -> usize {
        let mut width = 0;
        for node in nodes {
            match node {
                Node::Tok(i) => width += self.tok_width(*i, prev),
                Node::Group { open, items, close } => {
                    width += self.tok_width(*open, prev);
                    let keep = items.len() - drops_trailing_comma(self.toks, items) as usize;
                    width += self.flat_width(&items[..keep], prev);
                    width += self.tok_width(*close, prev);
                }
            }
        }
        width
    }

    fn tok_width(&self, i: usize, prev: &mut Option<usize>) -> usize {
        let space = prev.is_some_and(|p| {
            spacing::space_between(&self.toks[p], self.roles[p], &self.toks[i], self.roles[i])
        });
        *prev = Some(i);
        self.toks[i].text.len() + space as usize
    }

    fn flat(&mut self, nodes: &[Node]) {
        for node in nodes {
            match node {
                Node::Tok(i) => self.tok(*i),
                Node::Group { open, items, close } => {
                    self.tok(*open);
                    let keep = items.len() - drops_trailing_comma(self.toks, items) as usize;
                    self.flat(&items[..keep]);
                    self.tok(*close);
                }
            }
        }
    }

    /// Writes `nodes`, breaking brackets where they must or where the line
    /// would run past the limit. `indent` is the indentation of the line
    /// the sequence started on.
    fn seq(&mut self, nodes: &[Node], indent: usize) {
        if nodes.is_empty() {
            return;
        }
        // The bracket to open: where it is, its opener, contents and closer.
        let forced = nodes.iter().enumerate().find_map(|(n, node)| match node {
            Node::Group { open, items, close } if self.must_break(node) => {
                Some((n, *open, items, *close))
            }
            _ => None,
        });
        if forced.is_none() {
            let mut prev = if self.at_line_start { None } else { self.prev };
            if self.column() + self.flat_width(nodes, &mut prev) + self.tail <= self.width {
                return self.flat(nodes);
            }
            if let Some((cont, cuts)) = self.clause_cuts(nodes, indent) {
                return self.chain(nodes, indent, cont, &cuts);
            }
            // A condition too long for its line breaks at its operators,
            // before the inline body after its `:`.
            if let Some(b) = self.inline_body(nodes) {
                let mut prev = if self.at_line_start { None } else { self.prev };
                if self.column() + self.flat_width(&nodes[..=b], &mut prev) > self.width {
                    if let Some(cuts) = self.op_cuts(&nodes[..b]).filter(|_| self.chains) {
                        return self.chain(nodes, indent, indent + self.hang, &cuts);
                    }
                }
            }
        }
        // Opening the target of `=` (`slow[i, j] = ..`) frees no room for
        // the value after it.
        let target = (nodes.iter()).position(|n| {
            matches!(n, Node::Tok(i) if self.toks[*i].kind == K::Eq && self.roles[*i] == Role::Plain)
        });
        let pivot = forced.or_else(|| self.params_pivot(nodes)).or_else(|| {
            // The widest bracket with something in it: opening it up frees
            // the most room.
            nodes
                .iter()
                .enumerate()
                .skip(target.map_or(0, |t| t + 1))
                .filter_map(|(n, node)| match node {
                    Node::Group { open, items, close } => {
                        let width = self.flat_width(items, &mut None);
                        let is_list = top_level(self.toks, items).any(|k| k == K::Comma);
                        // Opening `a[i]` gains nothing.
                        (is_list || width >= MIN_BREAK_WIDTH)
                            .then_some((width, (n, *open, items, *close)))
                    }
                    _ => None,
                })
                .max_by_key(|&(width, (n, ..))| (width, n))
                .map(|(_, group)| group)
        });
        // Opening a bracket in the middle of a long condition would leave
        // the operands after it trailing its closer (`] and x`); break the
        // condition at its `and`/`or` instead.
        let loose = |(n, node): (usize, &Node)| match node {
            Node::Tok(i) if n + 1 < nodes.len() && self.roles[*i] == Role::Plain => {
                looseness(self.toks[*i].kind).is_some_and(|p| p >= 8)
            }
            _ => false,
        };
        let cuts = self
            .op_cuts(nodes)
            .filter(|_| self.chains && forced.is_none());
        let cont = indent + self.hang;
        if let (Some((pivot, ..)), Some(cuts)) = (pivot, &cuts) {
            // Opening a call in a later operand would cram the operands
            // before it onto the first line; break at the operators
            // instead when each operand then fits, but never in a header
            // before its inline body's `:` or `=>`.
            let body = nodes[..nodes.len() - 1].iter().rposition(
                |n| matches!(n, Node::Tok(i) if matches!(self.toks[*i].kind, K::Colon | K::FatArrow)),
            );
            let additive = matches!(nodes[cuts[0] - 1], Node::Tok(i) if looseness(self.toks[i].kind) > Some(0));
            let trailing = cuts[0] <= pivot
                && additive
                && body.is_none_or(|b| cuts[0] > b)
                && self.pieces_fit(nodes, cuts, cont);
            // Opening a bracket in a bound value's first operand would leave
            // the rest trailing its closer (`= f(x) == g(y)`).
            let bound = (0..pivot).any(|n| {
                matches!(nodes[n], Node::Tok(i) if self.toks[i].kind == K::Eq && self.roles[i] == Role::Plain)
            });
            let leading = bound
                && pivot < cuts[0]
                && body.is_none_or(|b| cuts[0] > b)
                && self.pieces_fit(nodes, cuts, cont);
            if trailing || leading || nodes.iter().enumerate().skip(pivot + 1).any(loose) {
                return self.chain(nodes, indent, cont, cuts);
            }
        }
        let Some((pivot, open, items, close)) = pivot else {
            // No bracket worth opening: break after the loosest operators.
            match cuts {
                Some(cuts) => self.chain(nodes, indent, cont, &cuts),
                None => self.flat(nodes),
            }
            return;
        };
        let tail = std::mem::take(&mut self.tail);
        self.seq(&nodes[..pivot], indent);
        self.broken(open, items, close, indent);
        self.tail = tail;
        self.seq(&nodes[pivot + 1..], indent);
    }

    /// The `:` before the inline body of an `if`, `elif` or `while` line.
    fn inline_body(&self, nodes: &[Node]) -> Option<usize> {
        let head = matches!(nodes[0], Node::Tok(0) if matches!(self.toks[0].kind, K::If | K::Elif | K::While));
        (head && self.nest == 0).then(|| {
            nodes[..nodes.len() - 1]
                .iter()
                .position(|n| matches!(n, Node::Tok(i) if self.toks[*i].kind == K::Colon))
        })?
    }

    /// Whether each piece of `nodes` cut at `cuts` fits flat, the first
    /// from the current column and the rest at `cont`.
    fn pieces_fit(&self, nodes: &[Node], cuts: &[usize], cont: usize) -> bool {
        let mut start = 0;
        cuts.iter().copied().chain([nodes.len()]).all(|end| {
            let column = if start == 0 { self.column() } else { cont };
            let tail = if end == nodes.len() { self.tail } else { 0 };
            let width = self.flat_width(&nodes[start..end], &mut None);
            start = end;
            column + width + tail <= self.width
        })
    }

    /// The parameter list of a declaration whose `= body` then fits after
    /// its `)`: `fn f(` .. `) -> T = body` rather than a bracket opened in
    /// the body.
    fn params_pivot<'n>(&self, nodes: &'n [Node]) -> Option<(usize, usize, &'n Vec<Node>, usize)> {
        if self.nest > 0 {
            return None;
        }
        let tok = |n: usize| match nodes[n] {
            Node::Tok(i) => Some((&self.toks[i], self.roles[i])),
            Node::Group { .. } => None,
        };
        let d = (0..nodes.len()).find(|&n| {
            tok(n).is_some_and(|(t, _)| t.kind == K::Fn || (t.kind == K::Ident && t.text == "law"))
        })?;
        let g = (d + 1..nodes.len()).find(|&n| matches!(nodes[n], Node::Group { .. }))?;
        let Node::Group { open, items, close } = &nodes[g] else {
            return None;
        };
        let eq = (g + 1..nodes.len())
            .any(|n| tok(n).is_some_and(|(t, r)| t.kind == K::Eq && r == Role::Plain));
        // One parameter on a line of its own reads worse than the body broken.
        let separated = items
            .iter()
            .any(|n| matches!(n, Node::Tok(i) if matches!(self.toks[*i].kind, K::Comma | K::Semi)));
        if !eq || self.toks[*open].kind != K::LParen || !separated {
            return None;
        }
        // Opened when the body then fits after `)`, or when the line would
        // run past the limit before the next bracket opens.
        let next = (g + 1..nodes.len()).find(|&n| matches!(nodes[n], Node::Group { .. }));
        let mut prev = if self.at_line_start { None } else { self.prev };
        let head = self.column()
            + self.flat_width(&nodes[..next.unwrap_or(nodes.len())], &mut prev)
            + next.is_some() as usize;
        let mut prev = Some(*close);
        let rest = self.flat_width(&nodes[g + 1..], &mut prev);
        (self.base_indent + 1 + rest + self.tail <= self.width || head > self.width)
            .then_some((g, *open, items, *close))
    }

    /// Where a comprehension or an `if`-`else` expression in brackets
    /// breaks: before each `for`, each filter `if`, and each `elif` and
    /// `else`, with the clauses at the indentation of the first, one level
    /// deeper when the `if` follows something (`x => if c: a` then `else: b`).
    fn clause_cuts(&self, nodes: &[Node], indent: usize) -> Option<(usize, Vec<usize>)> {
        let kind = |n: usize| match nodes[n] {
            Node::Tok(i) => Some(self.toks[i].kind),
            Node::Group { .. } => None,
        };
        let first_for = (1..nodes.len()).find(|&n| kind(n) == Some(K::For));
        let cuts: Vec<usize> = (1..nodes.len())
            .filter(|&n| match (kind(n), first_for) {
                (Some(K::For), _) => true,
                (Some(K::If), Some(f)) => n > f,
                (Some(K::Else | K::Elif), None) => true,
                _ => false,
            })
            .collect();
        if cuts.is_empty() {
            return None;
        }
        let first_if = (0..cuts[0]).find(|&n| kind(n) == Some(K::If));
        let bound = first_for.is_none() && first_if.is_some_and(|n| n > 0);
        // Outside brackets an `if` breaks at its clauses when a statement
        // binds it (`let x = if c: a`), its `elif` and `else` continuing it
        // one level deeper (R01.2.4), or when it is the statement, its
        // clauses then lines of the statement's own.
        let alone = self.nest == 0 && first_for.is_none() && first_if == Some(0);
        if self.nest == 0 && !bound && !alone {
            return None;
        }
        // An `elif` continues only a line that holds the whole `if` head, so
        // a head that would break itself keeps its clauses on it.
        let mut prev = if self.at_line_start { None } else { self.prev };
        let head = self.column() + self.flat_width(&nodes[..cuts[0]], &mut prev);
        if self.nest == 0 && head > self.width {
            return None;
        }
        Some((indent + bound as usize * self.indent, cuts))
    }

    /// Where `nodes` breaks after each of its loosest binary operators, one
    /// operand per line. A line that ends in an operator continues
    /// (`TokenKind::continues_line`), so this needs no brackets. None when
    /// `nodes` has no operator to break after, or is a comprehension or
    /// `if`-`else` expression, whose clauses come first.
    fn op_cuts(&self, nodes: &[Node]) -> Option<Vec<usize>> {
        let clause = |node: &Node| matches!(node, Node::Tok(i) if matches!(self.toks[*i].kind, K::For | K::If | K::Else));
        // Nor is a line whose `,` already splits it (`assert a < b, "why"`):
        // a cut would leave the part after the `,` trailing an operand.
        let comma = |node: &Node| matches!(node, Node::Tok(i) if self.toks[*i].kind == K::Comma);
        if nodes.iter().skip(1).any(clause) || nodes.iter().any(comma) {
            return None;
        }
        // `K: Hash + Eq` between `<` and `>`, or after `where` and before
        // the body's `=`, is a bound, not an operand.
        let mut angle = 0usize;
        let mut bounds = false;
        let ops: Vec<(u8, usize)> = nodes
            .iter()
            .enumerate()
            .filter_map(|(n, node)| match node {
                Node::Tok(i) if self.roles[*i] == Role::GenericOpen => {
                    angle += 1;
                    None
                }
                Node::Tok(i) if self.roles[*i] == Role::GenericClose => {
                    angle = angle.saturating_sub(1);
                    None
                }
                Node::Tok(i) if self.toks[*i].text == "where" || self.toks[*i].kind == K::Eq => {
                    bounds = self.toks[*i].text == "where";
                    None
                }
                Node::Tok(i)
                    if angle == 0
                        && !bounds
                        && n > 0
                        && n + 1 < nodes.len()
                        && self.roles[*i] == Role::Plain =>
                {
                    looseness(self.toks[*i].kind).map(|p| (p, n + 1))
                }
                _ => None,
            })
            .collect();
        let loosest = ops.iter().map(|(p, _)| *p).max()?;
        Some(
            ops.iter()
                .filter(|(p, _)| *p == loosest)
                .map(|(_, n)| *n)
                .collect(),
        )
    }

    /// Writes `nodes` with a line break before each of `cuts`, the lines
    /// after the first at `cont`.
    fn chain(&mut self, nodes: &[Node], indent: usize, cont: usize, cuts: &[usize]) {
        let outer_cont = self.cont;
        let mut start = 0;
        let tail = std::mem::take(&mut self.tail);
        for &cut in cuts {
            self.seq(&nodes[start..cut], if start == 0 { indent } else { cont });
            self.flush_pending();
            self.start_line(cont, false);
            self.cont = cont;
            start = cut;
        }
        self.tail = tail;
        self.seq(&nodes[start..], cont);
        self.cont = outer_cont;
    }

    /// Writes a bracket pair with one element per line.
    fn broken(&mut self, open: usize, items: &[Node], close: usize, indent: usize) {
        let outer_cont = self.cont;
        let inner = indent + self.indent;
        self.tok(open);
        self.cont = inner;
        self.nest += 1;
        // Elements end at a `,` or at the `;` before named parameters. A
        // comma inside `<..>` separates type arguments, not elements:
        // `Version<Tree<D, T>>` stays whole.
        let mut generic = 0usize;
        let elements: Vec<&[Node]> = items
            .split_inclusive(|n| {
                let Node::Tok(i) = n else { return false };
                match (self.roles[*i], self.toks[*i].kind) {
                    (Role::GenericOpen, _) => generic += 1,
                    (Role::GenericClose, K::Shr) => generic = generic.saturating_sub(2),
                    (Role::GenericClose, _) => generic = generic.saturating_sub(1),
                    _ => {}
                }
                generic == 0 && matches!(self.toks[*i].kind, K::Comma | K::Semi)
            })
            .collect();
        let wants_comma = takes_trailing_comma(self.toks, items);
        let table = self.lists_rows(open) && self.is_table(items, &elements, inner);
        // A long list of short elements fills its lines: `[-1, 0, 1, ..]`.
        let fills = self.lists_rows(open)
            && elements.len() > 4
            && !items.iter().any(|n| self.holds_comment(n))
            && (elements.iter()).all(|e| self.flat_width(e, &mut None) <= SHORT_ELEMENT);
        for (n, element) in elements.iter().enumerate() {
            let ends_with_comma = matches!(element.last(),
                Some(Node::Tok(i)) if matches!(self.toks[*i].kind, K::Comma | K::Semi));
            let adds_comma = n + 1 == elements.len() && wants_comma && !ends_with_comma;
            let mut prev = self.prev;
            let joins = (table && !self.starts_row(element) || fills)
                && n > 0
                && self.column() + self.flat_width(element, &mut prev) + adds_comma as usize
                    <= self.width;
            if !joins {
                self.flush_pending();
                self.start_line(inner, false);
            }
            // An element too long for its line puts each attribute on a
            // line of its own: `@reject(..)` above the parameter it marks.
            let mut element: &[Node] = element;
            let mut prev = self.prev;
            if inner + self.flat_width(element, &mut prev) + adds_comma as usize > self.width {
                while let Some(k) = self.attribute_len(element) {
                    self.seq(&element[..k], inner);
                    self.flush_pending();
                    self.start_line(inner, false);
                    element = &element[k..];
                }
            }
            self.tail = adds_comma as usize;
            self.seq(element, inner);
            self.tail = 0;
            if adds_comma {
                self.line.code.push(',');
            }
        }
        self.nest -= 1;
        self.flush_pending();
        for comment in &self.toks[close].leading {
            self.comment_line(inner, comment);
            self.at_line_start = false;
        }
        self.start_line(indent, false);
        // The closer's comments were just written.
        let tok = &self.toks[close];
        self.line.code.push_str(tok.text);
        self.at_line_start = false;
        self.prev = Some(close);
        if let Some(comment) = tok.trailing {
            self.pending = Some(comment);
        }
        self.cont = outer_cont;
    }

    /// The length of the `@name` or `@name(..)` that starts `nodes`, when
    /// something follows it.
    fn attribute_len(&self, nodes: &[Node]) -> Option<usize> {
        let tok = |n: usize| match nodes.get(n) {
            Some(Node::Tok(i)) => Some(self.toks[*i].kind),
            _ => None,
        };
        if tok(0) != Some(K::At) || tok(1) != Some(K::Ident) {
            return None;
        }
        let k = if matches!(nodes.get(2), Some(Node::Group { open, .. }) if self.toks[*open].kind == K::LParen)
        {
            3
        } else {
            2
        };
        (k < nodes.len()).then_some(k)
    }

    /// A list written in rows of several elements, each of which fits on a
    /// line, keeps its rows; a row too long for the width is refilled.
    fn is_table(&self, items: &[Node], elements: &[&[Node]], inner: usize) -> bool {
        let rest = || elements.iter().skip(1);
        is_list(self.toks, items)
            && !items.iter().any(|n| self.holds_comment(n))
            && rest().any(|e| self.starts_row(e))
            && rest().any(|e| !self.starts_row(e))
            && elements
                .iter()
                .all(|e| inner + self.flat_width(e, &mut None) < self.width)
    }

    /// A list or a tuple, but not a call's arguments.
    fn lists_rows(&self, open: usize) -> bool {
        let tok = &self.toks[open];
        tok.kind == K::LBracket
            || tok.kind == K::LParen
                && open > 0
                && spacing::space_between(
                    &self.toks[open - 1],
                    self.roles[open - 1],
                    tok,
                    self.roles[open],
                )
    }

    fn starts_row(&self, element: &[Node]) -> bool {
        match &element[0] {
            Node::Tok(i) | Node::Group { open: i, .. } => self.toks[*i].line_start,
        }
    }
}

fn top_level<'t>(toks: &'t [Tok], items: &'t [Node]) -> impl Iterator<Item = K> + 't {
    items.iter().filter_map(|n| match n {
        Node::Tok(i) => Some(toks[*i].kind),
        Node::Group { .. } => None,
    })
}

/// Whether a bracket's elements are a comma-separated list, which may end
/// in a comma, and not a comprehension or a block, which may not.
fn is_list(toks: &[Tok], items: &[Node]) -> bool {
    !top_level(toks, items).any(|k| matches!(k, K::For | K::Semi))
}

/// Written on one line, `[a, b,]` loses its last comma. `(a,)` keeps it:
/// there the comma is what makes it a tuple.
fn drops_trailing_comma(toks: &[Tok], items: &[Node]) -> bool {
    let commas = top_level(toks, items).filter(|k| *k == K::Comma).count();
    let ends_with_comma = matches!(items.last(), Some(Node::Tok(i)) if toks[*i].kind == K::Comma);
    ends_with_comma && commas >= 2 && is_list(toks, items)
}

/// Written one element per line, a list of two or more gains a last comma.
fn takes_trailing_comma(toks: &[Tok], items: &[Node]) -> bool {
    top_level(toks, items).any(|k| k == K::Comma) && is_list(toks, items)
}

/// How loosely a binary operator binds, for the operators a line may end in;
/// a long chain breaks after its loosest ones first.
fn looseness(kind: K) -> Option<u8> {
    if !kind.continues_line() {
        return None;
    }
    Some(match kind {
        K::Or => 9,
        K::And => 8,
        K::QuestionQuestion => 7,
        K::EqEq | K::NotEq | K::Lt | K::LtEq | K::GtEq | K::Spaceship => 6,
        K::Pipe => 5,
        K::Caret => 4,
        K::Amp => 3,
        K::Shl => 2,
        K::Plus | K::Minus => 1,
        _ => 0,
    })
}
