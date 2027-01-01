//! Types (spec §1.10 `type`).

use super::*;
use crate::grammar::Contextual;
use crate::ops::{self, Level};

impl Parser<'_> {
    /// A type; `A -> B` after any type is a fn type, and `Str of "ab"` a
    /// string over an alphabet.
    pub(super) fn ty(&mut self) {
        self.nested(Nest::Type, Self::ty_unguarded)
    }

    fn ty_unguarded(&mut self) {
        let (at, start) = (self.checkpoint(), self.span().start);
        // Only a prefix before a trait name: `dyn` itself remains a legal type name.
        if self.at(T::Ident)
            && self.text() == "dyn"
            && self.nth(1) == T::Ident
            && self.nth_word(1).is_none()
        {
            self.diagnostics
                .push(msgs::syntax::NO_DYN.error(self.span(), &[]));
            self.leaf(NodeKind::Error);
        }
        self.ty_atom();
        self.postfix_optional(at, start);
        if self.word() == Some(Contextual::Of) && self.nth(1) == T::Str {
            self.start_at(at, NodeKind::AlphabetType);
            self.bump_word(Contextual::Of);
            self.bump();
            self.finish();
        }
        if self.at(T::Arrow) {
            self.start_at(at, NodeKind::FnType);
            self.ret();
            self.finish();
        }
    }

    /// The former triangle spelling `[i in V][..i]` has one domain of pairs.
    fn ragged_dims(&mut self) -> bool {
        let shape = [
            T::LBracket,
            T::Ident,
            T::In,
            T::Ident,
            T::RBracket,
            T::LBracket,
            T::DotDot,
            T::Ident,
            T::RBracket,
        ];
        if !shape.iter().enumerate().all(|(i, &k)| self.nth(i) == k)
            || self.nth_text(1) != self.nth_text(7)
        {
            return false;
        }
        let span = Span::new(self.span().start, self.nth_span(8).end);
        let help = format!(
            "read the triangle in walk order with `[Pair<{}>]`",
            self.nth_text(3)
        );
        self.diagnostics
            .push(msgs::syntax::RAGGED_READ.error(span, &[]).with_help(help));
        self.start(NodeKind::Error);
        for _ in shape {
            self.bump();
        }
        self.finish();
        true
    }

    fn ty_atom(&mut self) {
        match self.peek() {
            T::Question => {
                self.start(NodeKind::OptionalType);
                self.bump();
                self.eat(T::Mut);
                self.ty();
                self.finish();
            }
            T::LBracket => {
                self.start(NodeKind::ArrayType);
                if !self.ragged_dims() {
                    self.list(NodeKind::Dims, T::RBracket, "the dimensions", |p| p.targ());
                }
                self.ty();
                self.finish();
            }
            T::LParen => self.paren_type(),
            T::Fn if self.nth(1) == T::LParen => self.fn_keyword_type(),
            T::Domain => {
                self.start(NodeKind::DomainBinder);
                self.bump();
                self.name("the domain's name");
                self.finish();
            }
            T::Ident if self.word() == Some(Contextual::TypeOf) && self.nth(1) == T::LParen => {
                self.start(NodeKind::TypeOfType);
                self.bump_word(Contextual::TypeOf);
                self.bump();
                self.expr();
                self.want(T::RParen, "`)` to close `type_of(..)`");
                self.finish();
            }
            T::Ident
                if self.word() == Some(Contextual::Wildcard)
                    && !ops::RANGE.contains(&self.nth(1)) =>
            {
                self.start(NodeKind::InferType);
                self.bump();
                self.finish();
            }
            // `n - 1..=6e5`: a name with arithmetic after it is a range's bound.
            T::Ident if ops::RANGE.contains(&self.nth(1)) || self.computed_bound() => {
                self.range_type()
            }
            T::Ident | T::SelfKw => self.path_type(),
            T::Int | T::Float | T::Minus | T::DotDot | T::DotDotEq => self.range_type(),
            T::Str | T::Char => {
                self.start(NodeKind::LiteralType);
                self.bump();
                while self.eat(T::Pipe) {
                    if matches!(self.peek(), T::Str | T::Char | T::Int) {
                        self.bump();
                    } else {
                        self.recover(codes::EXPECTED_TOKEN, "a literal after `|`");
                    }
                }
                self.finish();
            }
            _ => self.recover(codes::EXPECTED_TYPE, "a type"),
        }
    }

    /// `0..n`, `..=9`, `-1e9..=1e9`, and a literal union `1 | 2`.
    fn range_type(&mut self) {
        let next = self.nth(1);
        let arith = Self::arith(next);
        let alone = !ops::RANGE.contains(&next) && !arith;
        if self.at(T::Int) && alone {
            self.start(NodeKind::LiteralType);
            self.bump();
            while self.eat(T::Pipe) {
                self.want(T::Int, "a literal after `|`");
            }
            self.finish();
            return;
        }
        self.start(NodeKind::RangeType);
        self.expr_at(Level::Range);
        self.finish();
    }

    /// An operator a range type's bound computes with (`n - 1`, `1e9 + 7`).
    fn arith(t: T) -> bool {
        matches!(t, T::Plus | T::Minus | T::Star | T::Slash | T::Percent)
    }

    /// `n - 1..=6e5`: a name, arithmetic, and a range operator before the type ends; `A + B`
    /// with no range operator is a sum of bounds.
    fn computed_bound(&self) -> bool {
        if !Self::arith(self.nth(1)) {
            return false;
        }
        let mut depth = 0u32;
        let mut n = 2;
        loop {
            match self.nth(n) {
                t if ops::RANGE.contains(&t) && depth == 0 => return true,
                T::LParen | T::LBracket => depth += 1,
                T::RParen | T::RBracket if depth > 0 => depth -= 1,
                T::Ident | T::Int | T::Float | T::RParen | T::RBracket => {}
                t if Self::arith(t) => {}
                _ => return false,
            }
            n += 1;
        }
    }

    fn path_type(&mut self) {
        self.start(NodeKind::PathType);
        self.bump();
        while matches!(self.peek(), T::Dot | T::ColonColon) && self.nth(1) == T::Ident {
            self.bump();
            self.bump();
        }
        // `Mod(p)`: a type taking values. After type arguments, a `(`
        // is what follows the type, as in `fn f<S: Seq<B>>(xs: S)`.
        if self.at(T::Lt) {
            self.generic_args();
        } else if !self.bracket_type_args() && self.at(T::LParen) {
            self.list(
                NodeKind::ArgList,
                T::RParen,
                "the type's arguments",
                Self::arg,
            );
        }
        self.finish();
    }

    /// A type argument or a dimension: a type, a value such as `n - 1`
    /// or `1e9 + 7`, or `K: Ord` naming a parameter in an impl's head.
    pub(super) fn targ(&mut self) {
        if self.at(T::Ident) && self.nth(1) == T::Colon {
            return self.generic_param();
        }
        if self.value_ahead() {
            return self.range_type();
        }
        self.ty();
    }

    /// An arithmetic operator before the argument ends. A `[`-led argument is a table type,
    /// `[Two]7..=7`, never a value.
    fn value_ahead(&self) -> bool {
        if self.at(T::Question) || self.at(T::LBracket) {
            return false;
        }
        let mut depth = 0usize;
        for n in 0.. {
            match self.nth(n) {
                // An argument nested past the cap is too deep to read either way.
                T::LParen | T::LBracket | T::Lt if depth == MAX_NEST as usize => return false,
                T::LParen | T::LBracket | T::Lt => depth += 1,
                T::RParen | T::RBracket | T::Gt | T::Shr | T::Comma if depth == 0 => return false,
                T::RParen | T::RBracket | T::Gt => depth -= 1,
                // The second `>` closes this argument's list. An operator
                // after it belongs to the enclosing type, e.g. `+ Clone`.
                T::Shr if depth == 1 => return false,
                T::Shr => depth -= 2,
                T::Newline | T::Eof | T::Colon | T::Eq => return false,
                T::Plus
                | T::Minus
                | T::Star
                | T::Slash
                | T::Percent
                | T::DotDot
                | T::DotDotEq
                | T::Float
                    if depth == 0 =>
                {
                    return true
                }
                _ => {}
            }
        }
        false
    }

    /// `<T, 3, ?U>`. A `>>` closes two lists: the inner one takes the token,
    /// and the outer one closes on it too.
    pub(super) fn generic_args(&mut self) {
        self.start(NodeKind::GenericArgs);
        self.bump();
        let outer = std::mem::replace(&mut self.no_gt, true);
        loop {
            self.targ();
            if self.half_gt || !self.eat(T::Comma) || matches!(self.peek(), T::Gt | T::Shr) {
                break;
            }
        }
        if self.half_gt {
            self.half_gt = false;
        } else if self.at(T::Shr) {
            self.bump();
            self.half_gt = true;
        } else {
            self.want(T::Gt, "`>` to close the type arguments");
        }
        self.no_gt = outer;
        self.finish();
    }

    /// `()`, `(A, B)`, `(A) -> B`, or a record type `(lo: Int, ..R)`.
    /// `without (u, v)` after a row's rest `..R`.
    pub(super) fn row_without(&mut self) {
        self.bump_word(Contextual::Without);
        if self.want(T::LParen, "`(` and the fields it removes") {
            loop {
                self.want(T::Ident, "a field name");
                if !self.eat(T::Comma) || self.at(T::RParen) {
                    break;
                }
            }
            self.want(T::RParen, "`)` after the removed fields");
        }
    }

    /// `fn(V) -> V`: E0503, fixed to `V -> V` (or `(A, B) -> C`); the
    /// parameters still parse as the fn type's.
    fn fn_keyword_type(&mut self) {
        let word = self.span();
        let (mut depth, mut commas, mut close) = (0i32, 0, None);
        for n in 1.. {
            match self.nth(n) {
                T::LParen | T::LBracket | T::Lt => depth += 1,
                T::Shr => depth -= 2,
                T::RParen | T::RBracket | T::Gt => depth -= 1,
                T::Comma if depth == 1 => commas += 1,
                T::Eof | T::Newline => break,
                // Parameters nested past the cap are too deep to read either way.
                _ if depth > MAX_NEST as i32 => break,
                _ => {}
            }
            if depth <= 0 {
                close = Some(n);
                break;
            }
        }
        let open = self.nth_span(1);
        let edits = match close {
            Some(n) if commas == 0 && n > 2 && self.nth(n) == T::RParen => vec![
                (Span::new(word.start, open.end), String::new()),
                (self.nth_span(n), String::new()),
            ],
            _ => vec![(Span::new(word.start, open.start), String::new())],
        };
        let err = msgs::syntax::FN_TYPE_KEYWORD.error(word, &[]);
        self.diagnostics.push(err.with_edits("delete `fn`", edits));
        self.start(NodeKind::Error);
        self.bump();
        self.finish();
        self.paren_type();
    }

    fn paren_type(&mut self) {
        let field =
            |n| self.nth(n) == T::Ident && self.nth(n + 1) == T::Colon || self.nth(n) == T::DotDot;
        let binder = self.nth(1) == T::Domain && self.nth(2) == T::Ident && self.nth(3) == T::Comma;
        let record = field(1) || binder && field(4);
        if record {
            return self.list(NodeKind::RecordType, T::RParen, "the record type", |p| {
                p.start(NodeKind::RecordTypeField);
                if p.at(T::Domain) {
                    p.ty();
                } else if p.eat(T::DotDot) {
                    if !matches!(p.peek(), T::RParen | T::Comma) {
                        p.ty();
                        if p.word() == Some(Contextual::Without) {
                            p.row_without();
                        }
                    }
                } else {
                    p.want(T::Ident, "a field name");
                    p.want(T::Colon, "`:` and the field's type");
                    p.ty();
                }
                p.finish();
            });
        }
        self.list(NodeKind::TupleType, T::RParen, "the tuple type", |p| {
            p.eat(T::Mut);
            p.ty();
        });
    }
}

#[test]
fn value_lookahead_stops_at_a_shared_type_argument_closer() {
    use crate::ast::{AstNode, Bound};
    for space in ["", " "] {
        let src = format!("fn f<G: Next<K, List<V>{space}> + Clone>(g: G) = g\n");
        let file = crate::parse(&src);
        assert!(file.diagnostics.is_empty(), "{src}: {:?}", file.diagnostics);
        let bound = file.root.descendants().find_map(Bound::cast).unwrap();
        assert_eq!(bound.types().count(), 2);
        assert_eq!(file.root.text(), src);
    }
}
