//! A fn's signature: its name, generics, parameters, result and `where` clause.

use super::*;
use crate::grammar::Contextual as W;
use crate::ops;

impl Parser<'_> {
    pub(super) fn fn_decl(&mut self, at: Checkpoint) {
        self.start_at(at, NodeKind::FnDecl);
        self.eat(T::Pub);
        if self.word() == Some(W::Move) {
            self.bump_word(W::Move);
        }
        self.bump();
        if ops::prefix(self.peek()).is_some() && self.nth(1) == T::LParen {
            // `fn -(a: V) -> V`: a prefix operator (R12).
            self.start(NodeKind::OpFnName);
            self.bump();
            self.params();
            self.finish();
        } else if self.at(T::LParen) {
            self.start(NodeKind::OpFnName);
            self.params();
            if ops::binary(self.peek()).is_some() || self.at(T::In) {
                self.bump();
            } else {
                self.recover(codes::EXPECTED_TOKEN, "the operator this fn defines");
            }
            self.params();
            self.finish();
        } else {
            self.name("the fn's name");
            if self.at(T::Lt) {
                self.generics();
            }
            self.params();
        }
        self.colon_return_type();
        self.ret_or_half(true);
        if self.word() == Some(W::Uses) {
            self.start(NodeKind::UsesClause);
            self.bump_word(W::Uses);
            self.want(T::Ident, "a context's name");
            while self.eat(T::Comma) {
                self.want(T::Ident, "a context's name");
            }
            self.finish();
        }
        self.where_clause();
        // A header the lexer cut off at its body (`fn f(a: Int, b: List<`) still has that body.
        if self.at(T::Colon) || (self.at(T::Newline) && self.nth(1) == T::Indent) {
            self.block();
        } else if self.eat(T::Eq) {
            // `= ` then the value on an indented line of its own.
            if self.at(T::Newline) && self.nth(1) == T::Indent {
                self.bump();
                self.bump();
                self.expr();
                while self.eat(T::Newline) {}
                self.want(T::Dedent, "the end of the fn's value");
            } else {
                self.expr();
            }
        }
        self.finish();
    }

    /// `(a: T, b; c = 1)`: `;` starts the named-only params.
    pub(super) fn params(&mut self) {
        self.start(NodeKind::ParamList);
        if self.want(T::LParen, "`(` and the parameters") {
            // `(; c)` has no positional params.
            self.eat(T::Semi);
            while !matches!(self.peek(), T::RParen | T::Newline | T::Eof | T::Dedent) {
                self.param();
                if !(self.eat(T::Comma) || self.eat(T::Semi)) {
                    break;
                }
            }
            self.want(T::RParen, "`)` to close the parameters");
        }
        self.finish();
    }

    /// `mut` lends the caller's place and `var` owns the argument
    /// (R05.2.3); the two don't combine.
    fn param(&mut self) {
        // Recover the whole misplaced decorator so its arguments cannot become parameters.
        while self.at(T::At) && self.nth(1) == T::Ident {
            self.error_here(codes::EXPECTED_TOKEN, "a parameter without a decorator");
            self.start(NodeKind::Error);
            self.bump();
            self.bump();
            if self.at(T::LParen) {
                if let Some(end) = self.nth_closes(0) {
                    for _ in 0..=end {
                        self.bump();
                    }
                }
            }
            self.finish();
        }
        let start = self.span().start;
        self.start(NodeKind::Param);
        if self.word() == Some(W::Lazy) && self.nth(1) == T::Ident {
            self.lazy_param();
        }
        if (self.eat(T::Mut) || self.eat(T::Var)) && matches!(self.peek(), T::Mut | T::Var) {
            self.recover(codes::EXPECTED_TOKEN, "one of `mut` and `var`, not both");
        }
        if self.eat(T::DotDot) {
            self.name("the variadic parameter's name");
        } else if self.at(T::SelfKw) {
            self.bump();
        } else {
            // `while ok: K`: an outer label, then the inner name.
            if self.nth(1) == T::Ident && self.peek() != T::LParen {
                self.bump();
            }
            self.pattern();
        }
        if self.eat(T::Colon) {
            if self.at(T::Amp) && self.nth(1) == T::Mut {
                self.amp_mut_param(start);
            }
            if self.word() == Some(W::Yields) && self.nth(1) != T::Comma {
                self.yields_param();
            }
            self.ty();
        }
        if self.eat(T::Eq) {
            self.expr();
        }
        self.finish();
    }

    /// `lazy f: T`: no such mode (R05.2.3); the fix deletes `lazy`.
    fn lazy_param(&mut self) {
        let word = self.span();
        let to_name = Span::new(word.start, self.nth_span(1).start);
        let err = msgs::syntax::LAZY_PARAM.error(word, &[]);
        self.diagnostics
            .push(err.with_fix("delete `lazy`", to_name, ""));
        self.start(NodeKind::Error);
        self.bump_word(W::Lazy);
        self.finish();
    }

    /// `xs: yields T`: no such mode (R05.2.3), only a fn's result yields;
    /// the fix deletes `yields`.
    fn yields_param(&mut self) {
        let word = self.span();
        let to_ty = Span::new(word.start, self.nth_span(1).start);
        let err = msgs::syntax::YIELDS_PARAM.error(word, &[]);
        self.diagnostics
            .push(err.with_fix("delete `yields`", to_ty, ""));
        self.start(NodeKind::Error);
        self.bump_word(W::Yields);
        self.finish();
    }

    /// `x: &mut T`: there are no `&mut` types (R05.2.3); the fix writes
    /// `mut x: T`.
    fn amp_mut_param(&mut self, start: u32) {
        let amp = Span::new(self.span().start, self.nth_span(2).start);
        let edits = vec![
            (amp, String::new()),
            (Span::point(start), "mut ".to_string()),
        ];
        let err = msgs::syntax::AMP_MUT_PARAM.error(amp, &[]);
        self.diagnostics.push(err.with_write("mut x: T", edits));
        self.start(NodeKind::Error);
        self.bump();
        self.bump();
        self.finish();
    }

    /// `-> T`, `-> yields T`, `-> yields lends(a) T`, `-> lends mut T`: a fn's result and a fn
    /// type's alike.
    pub(super) fn ret(&mut self) {
        self.ret_or_half(false);
    }

    /// A declared fn's result also reads `> T`: after its parameters a `>` can only be `->`
    /// with its `-` lost, so the result type and the body still parse.
    fn ret_or_half(&mut self, half_arrow: bool) {
        let bare_lends = self.at(T::Lends);
        let half = half_arrow && self.at(T::Gt);
        if !self.at(T::Arrow) && !bare_lends && !half {
            return;
        }
        self.start(NodeKind::RetType);
        if bare_lends {
            let at = self.span();
            let err = msgs::syntax::LENDS_ARROW.error(at, &[]);
            let fix = Span::new(at.start, at.start);
            self.diagnostics
                .push(err.with_write("-> lends", vec![(fix, "-> ".into())]));
        } else {
            if half {
                let err = msgs::syntax::HALF_ARROW.error(self.span(), &[]);
                let fix = Span::point(self.span().start);
                self.diagnostics
                    .push(err.with_write("->", vec![(fix, "-".into())]));
            }
            self.bump();
        }
        if self.word() == Some(W::Yields) {
            self.bump_word(W::Yields);
        }
        if self.eat(T::Lends) {
            if self.at(T::LParen) {
                self.list(NodeKind::LendSrc, T::RParen, "the lent sources", |p| {
                    if p.at(T::SelfKw) {
                        p.start(NodeKind::Name);
                        p.bump();
                        p.finish();
                    } else {
                        p.name("a parameter's name");
                    }
                });
            }
            self.eat(T::Mut);
        }
        self.ty();
        self.finish();
    }

    /// `<T: Bound, const N: Int, U = Int>`. A `>>` that closes a bound's
    /// type arguments closes the list too.
    pub(super) fn generics(&mut self) {
        self.start(NodeKind::GenericParams);
        self.bump();
        while !matches!(self.peek(), T::Gt | T::Newline | T::Eof) && !self.half_gt {
            let before = self.pos;
            self.generic_param();
            if self.pos == before || self.half_gt || !self.eat(T::Comma) {
                break;
            }
        }
        if self.half_gt {
            self.half_gt = false;
        } else {
            self.want(T::Gt, "`>` to close the generic parameters");
        }
        self.finish();
    }

    pub(super) fn generic_param(&mut self) {
        self.start(NodeKind::GenericParam);
        let constant = self.eat(T::Const);
        if !constant {
            self.eat(T::Domain);
        }
        let name = self.text();
        self.name("a generic parameter's name");
        if !constant && self.at(T::Lt) {
            self.diagnostics
                .push(msgs::syntax::NO_HIGHER_KINDS.error(self.span(), &[&name]));
            self.start(NodeKind::Error);
            self.nested(Nest::Type, Self::generic_args);
            self.finish();
        }
        if self.eat(T::Colon) {
            if constant {
                self.ty();
            } else {
                self.bound();
            }
        }
        if self.eat(T::Eq) {
            self.ty();
        }
        self.finish();
    }

    pub(super) fn bound(&mut self) {
        self.start(NodeKind::Bound);
        self.ty();
        while self.eat(T::Plus) {
            self.ty();
        }
        self.finish();
    }

    /// `where T: A, U: B`, for fns, impls and laws alike.
    pub(super) fn where_clause(&mut self) {
        if self.word() != Some(W::Where) {
            return;
        }
        self.start(NodeKind::WhereClause);
        self.bump_word(W::Where);
        loop {
            self.start(NodeKind::WherePred);
            self.ty();
            if self.want(T::Colon, "`:` and a bound") {
                self.bound();
            }
            self.finish();
            if !self.eat(T::Comma) {
                break;
            }
        }
        self.finish();
    }
}
