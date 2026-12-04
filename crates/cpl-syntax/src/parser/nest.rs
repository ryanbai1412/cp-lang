//! The one nesting policy (recovery.md R6): expressions, patterns and types nest at most
//! [`MAX_NEST`] deep, counted together, a left-nested chain (`a + b + ..`, `f()()..`) a level
//! per operator. Past it the rest of the construct is one `Error` node and one "nested too
//! deep" diagnostic, so no stage that walks the tree recurses deeper, natively or in wasm.

use super::*;

/// How deep expressions, patterns and types nest.
pub(crate) const MAX_NEST: u32 = 256;

/// What a nesting level reads: a too-deep one's rest ends where its kind's encloser takes over.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Nest {
    Expr,
    Pattern,
    Type,
}

impl Parser<'_> {
    /// Reads one expression, pattern or type with `read`, one level deeper; past [`MAX_NEST`]
    /// it is an `Error` node instead.
    pub(super) fn nested<R: Default>(
        &mut self,
        kind: Nest,
        read: impl FnOnce(&mut Self) -> R,
    ) -> R {
        if self.nest >= MAX_NEST {
            self.start(NodeKind::Error);
            self.too_deep(kind);
            self.finish();
            return R::default();
        }
        self.nest += 1;
        let out = read(self);
        self.nest -= 1;
        if self.nest == 0 {
            self.said_too_deep = false;
        }
        out
    }

    /// Starts a `kind` node at `at` around a left-nested chain whose first operand it already
    /// wraps `wraps` times. Past [`MAX_NEST`] the chain so far and its rest are one `Error` node
    /// instead, and it gives `None`.
    pub(super) fn wrap_at(
        &mut self,
        at: Checkpoint,
        kind: NodeKind,
        wraps: &mut u32,
    ) -> Option<()> {
        self.wraps_again(at, wraps)?;
        self.start_at(at, kind);
        Some(())
    }

    /// Whether a left-nested chain whose first operand at `at` is wrapped `wraps` times may wrap
    /// it once more, as [`Parser::wrap_at`] without starting the node.
    pub(super) fn wraps_again(&mut self, at: Checkpoint, wraps: &mut u32) -> Option<()> {
        if self.nest + *wraps >= MAX_NEST {
            self.start_at(at, NodeKind::Error);
            self.too_deep(Nest::Expr);
            self.finish();
            return None;
        }
        *wraps += 1;
        Some(())
    }

    /// Says once per outermost construct that it nests too deep, and reads the rest of the
    /// construct here, brackets and blocks balanced, into the open node.
    fn too_deep(&mut self, kind: Nest) {
        if !std::mem::replace(&mut self.said_too_deep, true) {
            let diag = msgs::syntax::NESTED_TOO_DEEP.error(self.found_span(), &[&MAX_NEST]);
            self.diagnostics.push(diag);
        }
        // In a type `<..>` brackets too, and a `>>` closing the rest's last `<` leaves its other
        // half to the encloser. Outside brackets, a `=>` continues an expression (its lambdas)
        // and a `->` an expression or a type (a fn type), while the arm or lambda around a
        // pattern, or the lambda after a return type, reads its own. A `:` is the construct's
        // when an `if` or `else` in its rest asks for one.
        let angle = kind == Nest::Type;
        let (mut open, mut colons) = (0u32, 0u32);
        while !self.at(T::Eof) {
            let t = self.peek();
            let opens = matches!(t, T::LParen | T::LBracket | T::LBrace | T::Indent);
            let closes = matches!(t, T::RParen | T::RBracket | T::RBrace | T::Dedent);
            let continues = (t == T::FatArrow && kind == Nest::Expr)
                || (t == T::Arrow && kind != Nest::Pattern);
            if opens || (angle && t == T::Lt) {
                open += 1;
            } else if angle && t == T::Shr && open == 1 {
                self.bump();
                self.half_gt = true;
                return;
            } else if angle && t == T::Shr && open > 1 {
                open -= 2;
            } else if (closes || (angle && t == T::Gt)) && open > 0 {
                open -= 1;
            } else if open > 0 {
            } else if angle && matches!(t, T::Gt | T::Shr) {
                return;
            } else if t == T::If || (t == T::Else && self.nth(1) == T::Colon) {
                colons += 1;
            } else if t == T::Colon && colons > 0 {
                colons -= 1;
            } else if CLOSERS.contains(&t) && !continues {
                return;
            }
            self.bump();
        }
    }

    /// For each significant token, the significant token closing its group when it opens one
    /// that closes before its line ends. Any closer closes the innermost open bracket.
    pub(super) fn closes(significant: &[usize], tokens: &[Token]) -> Vec<Option<u32>> {
        let mut closes = vec![None; significant.len()];
        let mut open = Vec::new();
        for (k, &i) in significant.iter().enumerate() {
            let t = tokens[i].kind;
            if matches!(t, T::LParen | T::LBracket | T::LBrace) {
                open.push(k);
            } else if matches!(t, T::RParen | T::RBracket | T::RBrace) {
                if let Some(o) = open.pop() {
                    closes[o] = Some(k as u32);
                }
            } else if matches!(t, T::Newline | T::Eof) {
                open.clear();
            }
        }
        closes
    }

    /// How far ahead the group opening `n` tokens ahead closes, if it opens one closing on its
    /// line: asking at each of many nested brackets whether its group is a lambda's parameters
    /// reads no group twice.
    pub(super) fn nth_closes(&self, n: usize) -> Option<usize> {
        let here = self.here();
        let close = (*self.closes.get(here + n)?)? as usize;
        Some(close - here)
    }
}
