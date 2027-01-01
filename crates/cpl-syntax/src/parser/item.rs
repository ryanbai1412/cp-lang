//! Items (spec §1.10 `item`). An item's leading decorators are its first
//! children; members of a struct, enum, trait or impl recover per line.

use super::*;
use crate::grammar::Contextual as W;
use crate::ops::Level;

impl Parser<'_> {
    /// `@trusted:`, a statement and not a decorator (R09.5.4).
    pub(super) fn trusted_ahead(&self) -> bool {
        self.at(T::At)
            && self.glued(1)
            && self.nth_word(1) == Some(Contextual::Trusted)
            && self.nth(2) == T::Colon
    }

    pub(super) fn skip_line(&mut self) {
        self.start(NodeKind::Error);
        while !matches!(self.peek(), T::Newline | T::Eof | T::Dedent) {
            self.bump();
        }
        self.finish();
    }

    fn macro_ahead(&self) -> bool {
        self.at(T::Ident)
            && self.text() == "macro"
            && self.nth(1) == T::Ident
            && self.nth(2) == T::LParen
    }

    /// Whether an item starts here: a decorator, a directive or a
    /// declaration keyword, after an optional `pub`.
    pub(super) fn item_ahead(&self) -> bool {
        let k = usize::from(self.at(T::Pub));
        match self.nth(k) {
            T::At => !matches!(self.nth_word(k + 1), Some(W::Cpp | W::Intrinsic)),
            T::Fn | T::Struct | T::Enum | T::Trait | T::Impl | T::Use | T::Const => true,
            T::Type => self.nth(k + 1) == T::Ident,
            T::Domain => self.nth(k + 1) == T::Ident,
            T::Ident => {
                if self.macro_ahead() {
                    return true;
                }
                let word = self.nth_word(k);
                matches!(word, Some(W::Mod) if self.nth(k + 1) == T::Ident)
                    || matches!(word, Some(W::Extern | W::Move) if self.nth(k + 1) == T::Fn)
                    || matches!(word, Some(W::Context) if self.nth(k + 1) == T::Ident)
            }
            _ => false,
        }
    }

    pub(super) fn item(&mut self) {
        if self.macro_ahead() {
            self.diagnostics
                .push(msgs::syntax::NO_MACROS.error(self.span(), &[]));
            return self.skip_line();
        }
        if self.trusted_ahead() {
            return self.stmt();
        }
        if self.at(T::At) && self.nth(1) == T::Bang && self.glued(1) {
            // A directive heads the item written below it.
            self.directive();
            while self.eat(T::Newline) {}
            if !matches!(self.peek(), T::Eof | T::Dedent) {
                self.item();
            }
            return;
        }
        let at = self.checkpoint();
        while self.at(T::At) {
            self.decorator();
        }
        let k = usize::from(self.at(T::Pub));
        match self.nth(k) {
            T::Fn => self.fn_decl(at),
            T::Struct => self.struct_decl(at),
            T::Enum => self.enum_decl(at),
            T::Trait => self.trait_decl(at),
            T::Impl => self.impl_decl(at),
            T::Use => self.use_decl(at),
            T::Const => self.const_decl(at),
            T::Type => self.type_alias(at, NodeKind::TypeAlias),
            T::Domain => self.domain_decl(at),
            T::Ident if self.nth_word(k) == Some(W::Move) => self.fn_decl(at),
            T::Ident if self.nth_word(k) == Some(W::Extern) => {
                self.start_at(at, NodeKind::ExternDecl);
                self.eat(T::Pub);
                self.bump_word(W::Extern);
                self.bump();
                self.name("the extern fn's name");
                self.params();
                self.ret();
                self.finish();
            }
            T::Ident if self.nth_word(k) == Some(W::Mod) => {
                self.start_at(at, NodeKind::ModDecl);
                self.eat(T::Pub);
                self.bump_word(W::Mod);
                self.name("the module's name");
                self.mod_items();
                self.finish();
            }
            T::Ident if self.nth_word(k) == Some(W::Context) => {
                self.start_at(at, NodeKind::ContextDecl);
                self.eat(T::Pub);
                self.bump_word(W::Context);
                self.name("the context's name");
                if self.at(T::Colon) {
                    self.members(Self::field);
                }
                self.finish();
            }
            // Decorators on a statement, such as `@law` or a decorated `let`.
            _ => return self.stmt(),
        }
        self.end_line();
    }

    /// `domain N = e`.
    pub(super) fn domain_decl(&mut self, at: Checkpoint) {
        self.start_at(at, NodeKind::DomainDecl);
        self.bump();
        self.name("the domain's name");
        if self.want(T::Eq, "`=` and the domain's size") {
            self.expr();
            if self.at(T::Comma) && self.nth(1) == T::Ident && self.nth(2) == T::Eq {
                self.diagnostics.push(
                    msgs::syntax::PLANNED_UNDESIGNED
                        .error(self.span(), &[&"several domains on one line"])
                        .with_help("write a separate `domain` declaration on each line"),
                );
                self.skip_line();
            }
        }
        self.finish();
    }

    /// `pub const N: T = e`.
    pub(super) fn const_decl(&mut self, at: Checkpoint) {
        self.start_at(at, NodeKind::ConstDecl);
        self.eat(T::Pub);
        self.bump();
        self.name("the constant's name");
        if self.eat(T::Colon) {
            self.ty();
        }
        if self.want(T::Eq, "`=` and the constant's value") {
            self.expr();
        }
        self.finish();
    }

    /// A mod's body: `:` then an indented run of items, each an `Item`
    /// node as at the top level, so nested items read like top-level ones.
    fn mod_items(&mut self) {
        self.want(T::Colon, "`:` and the module's items");
        if !(self.at(T::Newline) && self.nth(1) == T::Indent) {
            return self.error_here(codes::EXPECTED_TOKEN, "an indented run of items");
        }
        self.bump();
        self.bump();
        while !matches!(self.peek(), T::Dedent | T::Eof) {
            if self.eat(T::Newline) {
                continue;
            }
            let before = self.pos;
            self.start(NodeKind::Item);
            self.item();
            if self.pos == before {
                self.start(NodeKind::Error);
                self.bump();
                self.finish();
            }
            self.finish();
        }
        self.want(T::Dedent, "the end of the module");
    }

    /// A declared name, in a `Name` node, so readers find it by kind.
    pub(super) fn name(&mut self, what: &str) {
        self.start(NodeKind::Name);
        if !self.eat(T::Ident) {
            self.error_here(codes::EXPECTED_NAME, what);
            if matches!(self.peek(), T::Int | T::Float) {
                self.bump();
            }
        }
        self.finish();
    }

    pub(super) fn directive(&mut self) {
        self.start(NodeKind::Directive);
        self.bump();
        self.bump();
        if self.at(T::Ident)
            && crate::grammar::Decorator::of(self.nth_text(0))
                == Some(crate::grammar::Decorator::Interactive)
        {
            let err = msgs::syntax::INTERACTIVE_DIRECTIVE.error(self.span(), &[]);
            self.diagnostics.push(err);
        }
        self.want(T::Ident, "the directive's name");
        if self.at(T::LParen) {
            self.list(NodeKind::ArgList, T::RParen, "the argument list", Self::arg);
        }
        self.finish();
        self.end_line();
    }

    /// `@path(args)`, and its newline: the decorated item follows.
    pub(super) fn decorator(&mut self) {
        self.start(NodeKind::Decorator);
        let at = self.span().start;
        self.bump();
        let named = (self.at(T::Ident))
            .then(|| crate::grammar::Decorator::of(self.text()))
            .flatten();
        self.want(T::Ident, "the decorator's name");
        while self.at(T::Dot) && self.nth(1) == T::Ident {
            self.bump();
            self.bump();
        }
        let args = self.pos;
        if self.at(T::LParen) {
            self.list(NodeKind::ArgList, T::RParen, "the argument list", Self::arg);
        }
        self.removed_decorator(named, at, args);
        self.eat(T::Newline);
        self.finish();
    }

    /// E0503 on a decorator spelling the language removed, with what replaced it (R06.4.3,
    /// R09.4.4). `args` is where its argument list starts.
    fn removed_decorator(
        &mut self,
        named: Option<crate::grammar::Decorator>,
        at: u32,
        args: usize,
    ) {
        use crate::grammar::Decorator as D;
        let words: Vec<&str> = (self.tokens[args..self.pos].iter())
            .filter(|t| t.kind == T::Ident)
            .map(|t| t.span.text(self.src))
            .collect();
        let end = self.tokens[..self.pos].last().map_or(at, |t| t.span.end);
        let span = Span::new(at, end);
        let alt =
            "`@alt(program)` marks a whole slow program for `cpl stress`, `@alt(f)` a slow `f`";
        let (diag, help) = match named {
            Some(D::Brute) => (
                msgs::stmt::ALT_MAIN_REMOVED.error(span, &[&"@brute"]),
                alt.into(),
            ),
            Some(D::Alt) if words == ["main"] => (
                msgs::stmt::ALT_MAIN_REMOVED.error(span, &[&"@alt(main)"]),
                alt.into(),
            ),
            Some(D::Checker) => (
                msgs::stmt::CHECKER_REMOVED.error(span, &[]),
                "`@check` marks the fn that judges an output".to_string(),
            ),
            Some(D::Allow) => {
                let lints: Vec<String> = words.iter().map(|w| format!("{w}: allow")).collect();
                let with = format!("with lint({})", lints.join(", "));
                let help = format!(
                    "write `{with}` as the first line of the body, or around the statement"
                );
                (msgs::stmt::ALLOW_REMOVED.error(span, &[]), help)
            }
            _ => return,
        };
        self.diagnostics.push(diag.with_help(help));
    }

    /// `:` then an indented run of members, one per line; a broken member
    /// ends at its newline.
    fn members(&mut self, member: fn(&mut Self)) {
        // `pub trait Signed`, `impl Signed for Int`: no members.
        if matches!(self.peek(), T::Newline | T::Eof | T::Dedent) {
            return;
        }
        self.start(NodeKind::Members);
        self.want(T::Colon, "`:` and the members");
        if self.at(T::Newline) && self.nth(1) == T::Indent {
            self.bump();
            self.bump();
            while !matches!(self.peek(), T::Dedent | T::Eof) {
                if self.eat(T::Newline) {
                    continue;
                }
                let before = self.pos;
                member(self);
                self.end_line();
                if self.pos == before {
                    self.bump();
                }
            }
            self.want(T::Dedent, "the end of the members");
        } else if !matches!(self.peek(), T::Newline | T::Eof) {
            // `impl Ord for P: fn lt(a, b) = b.v < a.v`: one member.
            member(self);
        } else {
            self.error_here(codes::EXPECTED_TOKEN, "an indented run of members");
        }
        self.finish();
    }

    fn field(&mut self) {
        let at = self.checkpoint();
        self.field_at(at);
    }

    /// A field from `at`, so the decorators read before it are its own.
    fn field_at(&mut self, at: Checkpoint) {
        self.start_at(at, NodeKind::FieldDecl);
        self.eat(T::Pub);
        self.eat(T::Var);
        self.name("a field's name");
        // `var top = 0`: the default gives the type.
        if self.eat(T::Colon) {
            self.ty();
        } else if !self.at(T::Eq) {
            self.want(T::Colon, "`:` and the field's type");
        }
        if self.eat(T::Eq) {
            self.expr();
        }
        self.finish();
    }

    /// A member that is a fn, a field or (in enums) a variant. The
    /// decorators before it are inside the member's node.
    fn fn_or(&mut self, other: fn(&mut Self, Checkpoint)) {
        let at = self.checkpoint();
        while self.at(T::At) {
            self.decorator();
        }
        if self.nth(usize::from(self.at(T::Pub))) == T::Fn {
            return self.fn_decl(at);
        }
        other(self, at);
    }

    fn struct_decl(&mut self, at: Checkpoint) {
        self.start_at(at, NodeKind::StructDecl);
        self.eat(T::Pub);
        self.bump();
        let name = self.text();
        self.name("the struct's name");
        if self.at(T::Lt) {
            self.generics();
        }
        if self.at(T::LParen)
            && self.nth(1) == T::Ident
            && self.nth(2) == T::RParen
            && self.nth(3) == T::Colon
        {
            self.diagnostics
                .push(msgs::syntax::NO_INHERITANCE.error(self.nth_span(1), &[&name]));
            self.start(NodeKind::Error);
            self.bump();
            self.bump();
            self.bump();
            self.finish();
        } else if self.at(T::LParen) {
            self.list(
                NodeKind::FieldList,
                T::RParen,
                "the struct's fields",
                Self::field,
            );
        }
        if self.at(T::Colon) && self.nth(1) != T::Newline {
            self.bump();
            self.field();
            while self.eat(T::Comma) {
                self.field();
            }
        } else if self.at(T::Colon) {
            self.members(|p| p.fn_or(Self::struct_member));
        }
        self.finish();
    }

    fn enum_decl(&mut self, at: Checkpoint) {
        self.start_at(at, NodeKind::EnumDecl);
        self.eat(T::Pub);
        self.bump();
        self.name("the enum's name");
        if self.at(T::Lt) {
            self.generics();
        }
        if self.eat(T::Eq) {
            loop {
                self.variant();
                if !self.eat(T::Pipe) {
                    break;
                }
            }
        } else if self.at(T::Colon) && self.nth(1) != T::Newline {
            // `enum Dir: N, E` is not derived (R01.10.2); keep the variants.
            self.error_here(codes::EXPECTED_TOKEN, "`=` before variants on one line");
            self.bump();
            self.variant();
            while self.eat(T::Comma) || self.eat(T::Pipe) {
                self.variant();
            }
        } else {
            self.members(|p| p.fn_or(Self::variant_at));
        }
        self.finish();
    }

    fn variant(&mut self) {
        let at = self.checkpoint();
        self.variant_at(at);
    }

    fn variant_at(&mut self, at: Checkpoint) {
        self.start_at(at, NodeKind::Variant);
        while self.at(T::At) {
            self.decorator();
        }
        self.name("a variant's name");
        if self.at(T::LParen) {
            self.bump();
            let mut n = 0;
            while !matches!(self.peek(), T::RParen | T::Newline | T::Eof) {
                n += 1;
                if self.at(T::Ident) && self.nth(1) == T::Colon {
                    self.field();
                } else {
                    self.unnamed_payload(n);
                }
                if !self.eat(T::Comma) {
                    break;
                }
            }
            self.want(T::RParen, "`)` to close the variant's fields");
        }
        if self.at(T::Eq) {
            self.variant_value();
        }
        self.finish();
    }

    /// `Neg = -1`: a variant's value is outside the design (decision 30.8).
    /// The value goes in an `Error` node, so the variant reads as one with
    /// none; it stops before `|`, which separates `=` variants.
    fn variant_value(&mut self) {
        let feature = "a variant's value, `Neg = -1`";
        let err = msgs::syntax::PLANNED_UNDESIGNED.error(self.span(), &[&feature]);
        self.diagnostics.push(err.with_help(
            "leave the value out: a variant's `Int` is its position; for other numbers \
             write `impl Into<Int>` for the enum, as std.math's `Sign` does",
        ));
        self.start(NodeKind::Error);
        self.bump();
        self.expr_at(crate::ops::Level::BitXor);
        self.finish();
    }

    /// `One(T)` or `Merge(a, b: Ship)`: a payload field with no name of its
    /// own, reported with a fix naming a type `v`, `v2`, ... (R01 `fields`).
    fn unnamed_payload(&mut self, n: usize) {
        let span = self.span();
        let mut err = msgs::syntax::UNNAMED_PAYLOAD.error(span, &[]);
        if self.text().starts_with(|c: char| c.is_uppercase()) {
            let name = if n == 1 {
                "v".to_string()
            } else {
                format!("v{n}")
            };
            let at = Span::new(span.start, span.start);
            err = err.with_fix(format!("name it `{name}`"), at, format!("{name}: "));
        }
        self.diagnostics.push(err);
        self.start(NodeKind::FieldDecl);
        self.ty();
        self.finish();
    }

    fn trait_decl(&mut self, at: Checkpoint) {
        self.start_at(at, NodeKind::TraitDecl);
        self.eat(T::Pub);
        self.bump();
        self.name("the trait's name");
        if self.at(T::Lt) {
            self.generics();
        }
        // `trait Both = A + B where ...`: an alias.
        if self.eat(T::Eq) {
            self.bound();
            self.where_clause();
            return self.finish();
        }
        if self.eat(T::LParen) {
            self.bound();
            self.want(T::RParen, "`)` to close the supertraits");
        } else if self.at(T::Colon) && self.nth(1) == T::Ident && self.nth(2) != T::Colon {
            self.bump();
            self.bound();
        }
        if self.at(T::Colon) && self.nth(1) == T::Ident && self.nth(2) == T::Colon {
            self.bump();
            self.field();
            while self.eat(T::Comma) {
                self.field();
            }
        } else {
            self.members(|p| p.assoc_member(Self::field_at));
        }
        self.finish();
    }

    fn impl_decl(&mut self, at: Checkpoint) {
        self.start_at(at, NodeKind::ImplDecl);
        self.bump();
        if self.at(T::Lt) {
            self.generics();
        }
        self.bound();
        if self.eat(T::For) {
            self.ty();
        }
        self.where_clause();
        if self.at(T::Colon) {
            self.members(|p| p.assoc_member(Self::impl_member));
        }
        self.finish();
    }

    /// A trait's or impl's member: `type`, `law`, a fn, or `other`.
    fn assoc_member(&mut self, other: fn(&mut Self, Checkpoint)) {
        if self.at(T::Type) {
            let at = self.checkpoint();
            return self.type_alias(at, NodeKind::AssocType);
        }
        if self.law_ahead() {
            let at = self.checkpoint();
            return self.law_decl(at);
        }
        self.fn_or(other);
    }

    fn law_ahead(&self) -> bool {
        self.word() == Some(W::Law) && self.nth(1) == T::Ident
    }

    /// `law assoc(a: T, b: T) where T: Eq = e` (R08.3).
    fn law_decl(&mut self, at: Checkpoint) {
        self.start_at(at, NodeKind::LawDecl);
        self.bump_word(W::Law);
        self.name("the law's name");
        self.params();
        self.where_clause();
        if self.want(T::Eq, "`=` and the law's condition") {
            self.expr();
        }
        self.finish();
    }

    /// A struct member other than a fn: a field, `const zero = e` (R12),
    /// `let BASE = 5` (R02.6), `domain Idx = 0..src.len` (R04) or a `law`
    /// the struct states (R08.3).
    fn struct_member(&mut self, at: Checkpoint) {
        match self.nth(usize::from(self.at(T::Pub))) {
            T::Const => self.const_decl(at),
            T::Let => self.let_stmt(at),
            T::Domain if self.nth(1) == T::Ident => self.domain_decl(at),
            _ if self.law_ahead() => self.law_decl(at),
            _ => self.field_at(at),
        }
    }

    /// An impl member other than a fn, a `type` or a `law`: `const name = e`
    /// (R12) or `let count = e` (R04).
    fn impl_member(&mut self, at: Checkpoint) {
        match self.nth(usize::from(self.at(T::Pub))) {
            T::Const => self.const_decl(at),
            T::Let => self.let_stmt(at),
            _ => self.recover(
                codes::EXPECTED_TOKEN,
                "a fn, a `type`, a `law`, a `const` or a `let`",
            ),
        }
    }

    /// `type Name<G>: Bound = T`; a trait's associated type has no `= T`.
    fn type_alias(&mut self, at: Checkpoint, node: NodeKind) {
        self.start_at(at, node);
        self.eat(T::Pub);
        self.bump();
        self.name("the type's name");
        if self.at(T::Lt) {
            self.generics();
        }
        if self.eat(T::Colon) {
            self.bound();
        }
        if self.eat(T::Eq) {
            self.ty();
        }
        self.finish();
    }

    fn use_decl(&mut self, at: Checkpoint) {
        self.start_at(at, NodeKind::UseDecl);
        self.eat(T::Pub);
        self.bump();
        self.want(T::Ident, "the module's path");
        while self.at(T::Dot) && self.nth(1) == T::Ident {
            self.bump();
            self.bump();
        }
        if self.at(T::Dot) && self.nth(1) == T::LBrace {
            self.bump();
            self.list(NodeKind::UseNames, T::RBrace, "the imported names", |p| {
                p.want(T::Ident, "a name");
            });
        } else if self.at(T::Dot) && self.nth(1) == T::Star {
            self.bump();
            self.bump();
        } else if self.at(T::Dot) {
            self.bump();
            self.want(T::Ident, "a module or a name after `.`");
        }
        if self.word() == Some(W::As) {
            self.bump_word(W::As);
            self.name("the module's local name");
        }
        self.finish();
    }

    /// `let (domain N, i) = e`, or `let (N, i) = e`.
    pub(super) fn domain_let(&mut self) {
        self.start(NodeKind::DomainDecl);
        self.bump();
        self.bump();
        if self.at(T::Domain) {
            self.bump();
        }
        self.name("the domain's name");
        while self.eat(T::Comma) {
            self.pattern();
        }
        self.want(T::RParen, "`)` to close the domain binding");
        if self.want(T::Eq, "`=` and the domain's size") {
            self.expr_at(Level::Expr);
        }
        self.finish();
    }
}
