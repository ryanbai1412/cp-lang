//! A file's tree: its items, the trivia between them and its end.

use crate::ast::{self, AstNode};
use crate::items::split_items;
use crate::lexer::lex;
use crate::token::{Token, TokenKind};
use crate::tree::{GreenBuilder, GreenElement, GreenNode, SyntaxNode};
use cpl_diag::{Diagnostic, Fix, Span};

/// The kinds of node in the tree.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum NodeKind {
    /// The whole file: its items, the trivia between them and `Eof`.
    File,
    /// One top-level item (`split_items`): the comment lines directly above
    /// it, then its first token to its last.
    Item,
    /// Bytes the parser skipped. Already reported.
    Error,
    /// A required child that was not written: zero width, already reported.
    Missing,
    /// A name a declaration introduces: a fn's, a type's, a field's, a
    /// parameter's. Holds the `Ident`, or a `Missing` node.
    Name,
    /// A number, string, raw string or char, `true` or `false`.
    Literal,
    /// `{x}` or `{x:.2f}` in a string `Literal`: the value and its format.
    Interp,
    /// `_` where a value goes: an end of `_..=_`.
    HoleExpr,
    /// An expression not written where one goes, as in `g(` or `let a =`: zero width,
    /// already reported. The editor completes there.
    MissingExpr,
    /// A name used as a value: `x`, `self`.
    NameRef,
    /// `(e)`.
    ParenExpr,
    /// `()`, `(a, b)`, `(a,)`.
    TupleExpr,
    /// `[a, b]`.
    ListExpr,
    /// `[k: v, ...]`, `[:]`.
    MapExpr,
    /// `k: v` in a map.
    MapEntry,
    /// `[body for p in xs if c]`.
    CompExpr,
    /// `for p in xs if c` in a comprehension or a generator.
    CompClause,
    /// `f(x) for x in xs`, a call's argument.
    GeneratorExpr,
    /// `[D, E] (d, e) => body`.
    TableExpr,
    /// `[n] value`: a table of `n` cells, each `value`.
    TableFill,
    /// `(name: e, ...)`.
    RecordExpr,
    /// `name: e`, or `name:` for the variable `name`.
    RecordField,
    /// `..e` or `..e without (u, v)` in a record expression.
    RecordRest,
    /// `Name<T>`: a name with type arguments, as a value.
    GenericExpr,
    /// `+` where a value goes: the fn `(a, b) => a + b`.
    OpValue,
    /// `@intrinsic("name")`, `@cpp("code")`.
    IntrinsicExpr,
    /// `{ s; s; value }`.
    BlockExpr,
    /// `.0`, `.name`: the fn that reads that field.
    FieldFn,
    /// `mut a[i]`: a place, named for writing (R05.3.4).
    MutExpr,
    /// `lend mut place`, `lend place`: a `lends` body's place; code after
    /// it is write-back (R05.6.3).
    LendStmt,
    /// `T: Ord` in an `if`: true where `T` meets the bound (R08 §190).
    BoundCond,
    /// `x with f: v, g: w`: `x` with those fields replaced.
    WithExpr,
    /// `-x`, `not x`, `~x`.
    PrefixExpr,
    /// `a + b`, with the operator from `ops::BINARY`.
    BinExpr,
    /// `a < b <= c`: one comparison chain.
    CompareExpr,
    /// `lo..hi`, `..=hi`, `lo..`, `lo..hi by s`.
    RangeExpr,
    /// `f(args)`.
    CallExpr,
    /// `(a, name: b)` after a callee.
    ArgList,
    /// One argument: `e`, `name: e`, `mut e`.
    Arg,
    /// `a[i, j]`.
    IndexExpr,
    /// `[i, j]` after an indexed value.
    IndexList,
    /// `a.f`, `t.0`.
    FieldExpr,
    /// `x?`.
    TryExpr,
    /// `x!`.
    UnwrapExpr,
    /// `x is P`.
    IsExpr,
    /// `best max= x`.
    KeepExpr,
    /// `(place ??= init)`: the place, filled with `init` when it holds nothing, read on as a
    /// place (decision 1.10).
    FillExpr,
    /// `x => e`, `(a, b) => e`.
    LambdaExpr,
    /// A lambda's parameters: one pattern, or `(p, q: T)`.
    ParamList,
    /// `_`.
    WildcardPat,
    /// `x`, `None`, `Some(v)`, `Color.Red`, `E::V(a)`.
    PathPat,
    /// `(p, q)` after a variant path.
    PatArgs,
    /// `(p, q)`.
    TuplePat,
    /// `(p)`: a pattern in parentheses, one element and no comma.
    ParenPat,
    /// `(x: a, y)`: a record's fields, by name.
    RecordPat,
    /// `x: a`, or `y:` for `y: y`.
    RecordPatField,
    /// `..` in `(u:, ..)`: the fields a record pattern leaves out.
    RecordPatRest,
    /// `1`, `-1`, `"s"`.
    LiteralPat,
    /// `p | q`.
    OrPat,
    /// `: stmts` on its line, or `:` then an indented run of statements.
    Block,
    /// `let p: T = e else: ...`, also `var`.
    LetStmt,
    ExprStmt,
    /// `place = e`, `place += e`, `place f= e`.
    AssignStmt,
    ReturnStmt,
    BreakStmt,
    ContinueStmt,
    YieldStmt,
    /// `assert c, message`.
    AssertStmt,
    /// `if c: ... elif c: ... else: ...`.
    IfStmt,
    /// `if c: a elif d: b else: e` as a value.
    IfExpr,
    ElifClause,
    ElseClause,
    /// A condition: comma-separated tests and `let p = e` bindings.
    Condition,
    /// `let p = e` inside a condition.
    LetCond,
    WhileStmt,
    ForStmt,
    /// `p in xs if f`.
    ForClause,
    /// `match e:` and its arms, as a statement or a value.
    MatchExpr,
    /// `p if g => body`.
    MatchArm,
    /// `with ctx(..): ...`.
    WithStmt,
    UncheckedStmt,
    /// `@trusted: ...` (R09.5.4).
    TrustedStmt,
    /// `repeat k: ...`.
    RepeatStmt,
    /// `Name`, `a.B`, `Vec<Int>`.
    PathType,
    /// `<T, 3>` after a type's name.
    GenericArgs,
    /// `?T`.
    OptionalType,
    /// `[D]T`, `[n, m]T`.
    ArrayType,
    /// `[D]` before an array's element type.
    Dims,
    /// `(A, B)`, `()`.
    TupleType,
    /// `(lo: Int, hi: V, ..R)`.
    RecordType,
    /// `name: T` in a record type.
    RecordTypeField,
    /// `(A, B) -> C`.
    FnType,
    /// `uses io, rng` after a fn's signature.
    UsesClause,
    /// `(a: T, b: U)` after a struct's name.
    FieldList,
    /// `Str of "ab"`.
    AlphabetType,
    /// `domain I` in a type: a domain the value brings with it.
    DomainBinder,
    /// `0..n`, `..=9` as a type.
    RangeType,
    /// `1 | 2 | 3`, `"a" | "b"`.
    LiteralType,
    /// `_` as a type: the checker infers it.
    InferType,
    /// `type_of(f)`, `type_of(+)`: the type of a fn or an operator.
    TypeOfType,
    /// `@!name(args)` on its own line.
    Directive,
    /// `@name(args)` before an item; part of that item.
    Decorator,
    /// `fn name<G>(params) -> R where ..: body`, or a signature without one.
    FnDecl,
    /// `(a: T) + (b: T)`: an operator fn's name.
    OpFnName,
    /// `name: T = default`, `while ok: K`, `..rest: T`, `self`.
    Param,
    /// `-> yields T`, `-> lends (a) T`.
    RetType,
    /// `(a, b)` after `lends`.
    LendSrc,
    /// `<T: Bound = D, const N: Int>`.
    GenericParams,
    GenericParam,
    /// `A + B`.
    Bound,
    /// `where T: A, U: B`.
    WhereClause,
    /// `T: A` in a where clause.
    WherePred,
    StructDecl,
    /// `pub var name: T = e`.
    FieldDecl,
    EnumDecl,
    /// `Name(fields)` in an enum.
    Variant,
    TraitDecl,
    /// `type Name: Bound` in a trait, `type Name = T` in an impl.
    AssocType,
    ImplDecl,
    /// `type Name<G> = T`.
    TypeAlias,
    /// `domain N = e`, `let (domain N, ..) = e`.
    DomainDecl,
    /// `pub const N: T = e`, at the top or in a body.
    ConstDecl,
    /// `context io:` and its fields.
    ContextDecl,
    /// `mod m:` and its items, each an `Item` as at the top level.
    ModDecl,
    /// `extern fn name(params) -> R`.
    ExternDecl,
    /// `use a.b.{c, d}`.
    UseDecl,
    /// `{c, d}` in a use.
    UseNames,
    /// `law name(params) where ..= condition` in a trait or impl.
    LawDecl,
    /// An item's indented members: fields, variants, fns, laws.
    Members,
}

/// How each node kind is named in a diagnostic, in declaration order: one row per kind, so a
/// new kind does not compile until it has a row.
pub(crate) const WORDS: [(NodeKind, &str); NodeKind::Members as usize + 1] = [
    (NodeKind::File, "a file"),
    (NodeKind::Item, "an item"),
    (NodeKind::Error, "text that does not parse"),
    (NodeKind::Missing, "a missing part"),
    (NodeKind::Name, "a name"),
    (NodeKind::Literal, "a literal"),
    (NodeKind::Interp, "a `{x}` in a string"),
    (NodeKind::HoleExpr, "a `_` value"),
    (NodeKind::MissingExpr, "a missing expression"),
    (NodeKind::NameRef, "a name"),
    (NodeKind::ParenExpr, "an expression in parentheses"),
    (NodeKind::TupleExpr, "a tuple"),
    (NodeKind::ListExpr, "a list"),
    (NodeKind::MapExpr, "a map"),
    (NodeKind::MapEntry, "a map entry `k: v`"),
    (NodeKind::CompExpr, "a list comprehension"),
    (NodeKind::CompClause, "a comprehension's `for` clause"),
    (NodeKind::GeneratorExpr, "a generator `f(x) for x in xs`"),
    (NodeKind::TableExpr, "a table `[D] d => value`"),
    (
        NodeKind::TableFill,
        "a table filled with one value, `[n] value`",
    ),
    (NodeKind::RecordExpr, "a record"),
    (NodeKind::RecordField, "a record field"),
    (NodeKind::RecordRest, "a record's `..rest`"),
    (
        NodeKind::GenericExpr,
        "a name with type arguments as a value, `Name<T>`",
    ),
    (NodeKind::OpValue, "an operator as a value"),
    (NodeKind::IntrinsicExpr, "an intrinsic"),
    (NodeKind::BlockExpr, "a block `{ s; value }`"),
    (NodeKind::FieldFn, "a field fn `.name`"),
    (NodeKind::MutExpr, "a `mut` place"),
    (NodeKind::LendStmt, "`lend`"),
    (NodeKind::BoundCond, "a bound test `T: Trait`"),
    (NodeKind::WithExpr, "a `with` update"),
    (NodeKind::PrefixExpr, "a prefix operation"),
    (NodeKind::BinExpr, "an operation `a + b`"),
    (NodeKind::CompareExpr, "a comparison"),
    (NodeKind::RangeExpr, "a range"),
    (NodeKind::CallExpr, "a call"),
    (NodeKind::ArgList, "an argument list"),
    (NodeKind::Arg, "an argument"),
    (NodeKind::IndexExpr, "an index `a[i]`"),
    (NodeKind::IndexList, "an index list"),
    (NodeKind::FieldExpr, "a field access"),
    (NodeKind::TryExpr, "a `?`"),
    (NodeKind::UnwrapExpr, "a `!`"),
    (NodeKind::IsExpr, "an `is` test"),
    (NodeKind::KeepExpr, "a keep `best max= x`"),
    (NodeKind::FillExpr, "a fill `place ??= init`"),
    (NodeKind::LambdaExpr, "a lambda"),
    (NodeKind::ParamList, "a parameter list"),
    (NodeKind::WildcardPat, "a `_` pattern"),
    (NodeKind::PathPat, "a name pattern"),
    (NodeKind::PatArgs, "a variant's patterns"),
    (NodeKind::TuplePat, "a tuple pattern"),
    (NodeKind::ParenPat, "a pattern in parentheses"),
    (NodeKind::RecordPat, "a record pattern"),
    (NodeKind::RecordPatField, "a record pattern's field"),
    (NodeKind::RecordPatRest, "a record pattern's `..`"),
    (NodeKind::LiteralPat, "a literal pattern"),
    (NodeKind::OrPat, "an or-pattern `p | q`"),
    (NodeKind::Block, "a block"),
    (NodeKind::LetStmt, "a `let`"),
    (NodeKind::ExprStmt, "an expression statement"),
    (NodeKind::AssignStmt, "an assignment"),
    (NodeKind::ReturnStmt, "`return`"),
    (NodeKind::BreakStmt, "`break`"),
    (NodeKind::ContinueStmt, "`continue`"),
    (NodeKind::YieldStmt, "`yield`"),
    (NodeKind::AssertStmt, "`assert`"),
    (NodeKind::IfStmt, "an `if`"),
    (NodeKind::IfExpr, "an `if` value"),
    (NodeKind::ElifClause, "an `elif`"),
    (NodeKind::ElseClause, "an `else`"),
    (NodeKind::Condition, "a condition"),
    (NodeKind::LetCond, "a `let` condition"),
    (NodeKind::WhileStmt, "a `while` loop"),
    (NodeKind::ForStmt, "a `for` loop"),
    (NodeKind::ForClause, "a `for` clause"),
    (NodeKind::MatchExpr, "a `match`"),
    (NodeKind::MatchArm, "a match arm"),
    (NodeKind::WithStmt, "a `with` block"),
    (NodeKind::UncheckedStmt, "an `unchecked` block"),
    (NodeKind::TrustedStmt, "a `@trusted` block"),
    (NodeKind::RepeatStmt, "a `repeat` loop"),
    (NodeKind::PathType, "a named type"),
    (NodeKind::GenericArgs, "type arguments"),
    (NodeKind::OptionalType, "an optional type `?T`"),
    (NodeKind::ArrayType, "an array type `[D]T`"),
    (NodeKind::Dims, "an array's dimensions"),
    (NodeKind::TupleType, "a tuple type"),
    (NodeKind::RecordType, "a record type"),
    (NodeKind::RecordTypeField, "a record type's field"),
    (NodeKind::FnType, "a fn type"),
    (NodeKind::UsesClause, "a `uses` clause"),
    (NodeKind::FieldList, "a field list"),
    (NodeKind::AlphabetType, "an alphabet type `Str of \"ab\"`"),
    (NodeKind::DomainBinder, "a domain in a type, `domain I`"),
    (NodeKind::RangeType, "a range type"),
    (NodeKind::LiteralType, "a literal type"),
    (NodeKind::InferType, "a `_` type"),
    (NodeKind::TypeOfType, "a `type_of` type"),
    (NodeKind::Directive, "a directive `@!name`"),
    (NodeKind::Decorator, "a decorator"),
    (NodeKind::FnDecl, "a fn"),
    (NodeKind::OpFnName, "an operator fn's name"),
    (NodeKind::Param, "a parameter"),
    (NodeKind::RetType, "a result type"),
    (NodeKind::LendSrc, "a `lends` list"),
    (NodeKind::GenericParams, "type parameters"),
    (NodeKind::GenericParam, "a type parameter"),
    (NodeKind::Bound, "a bound"),
    (NodeKind::WhereClause, "a `where` clause"),
    (NodeKind::WherePred, "a `where` bound"),
    (NodeKind::StructDecl, "a struct"),
    (NodeKind::FieldDecl, "a field"),
    (NodeKind::EnumDecl, "an enum"),
    (NodeKind::Variant, "a variant"),
    (NodeKind::TraitDecl, "a trait"),
    (NodeKind::AssocType, "an associated type"),
    (NodeKind::ImplDecl, "an impl"),
    (NodeKind::TypeAlias, "a type alias"),
    (NodeKind::DomainDecl, "a domain"),
    (NodeKind::ConstDecl, "a const"),
    (NodeKind::ContextDecl, "a context"),
    (NodeKind::ModDecl, "a `mod`"),
    (NodeKind::ExternDecl, "an extern fn"),
    (NodeKind::UseDecl, "a `use`"),
    (NodeKind::UseNames, "a `use`'s names"),
    (NodeKind::LawDecl, "a law"),
    (NodeKind::Members, "an item's members"),
];

impl NodeKind {
    /// How the node is named in a diagnostic, as `TokenKind::describe` names a token.
    pub fn describe(self) -> &'static str {
        let (kind, word) = WORDS[self as usize];
        debug_assert_eq!(kind, self);
        word
    }
}

/// One file's syntax.
#[derive(Clone, Debug)]
pub struct SyntaxFile {
    pub root: SyntaxNode,
    /// What was wrong with the file's text, in file positions.
    pub diagnostics: Vec<Diagnostic>,
}

impl SyntaxFile {
    /// The file's items, in order.
    pub fn items(&self) -> impl Iterator<Item = SyntaxNode> + '_ {
        self.root.children().filter(|n| n.kind() == NodeKind::Item)
    }

    /// The module's decorators, such as `@role(prelude)` (R11.6): those at
    /// the file's top, above its first `use`. A `use` takes no decorator of
    /// its own, so the ones it holds are the module's.
    pub fn decorators(&self) -> Vec<ast::Decorator> {
        let first = self.items().next().and_then(ast::Item::cast);
        match first.and_then(|i| i.decl()) {
            Some(ast::Decl::Use(u)) => u.decorators().collect(),
            _ => Vec::new(),
        }
    }
}

/// Where the comments that belong to the next item start in the trivia
/// before it: the comment lines directly above it, with no blank line
/// between them or below the last. They move and format with the item, and
/// its docs are read from them.
fn attached_comments(src: &str, before: &[Token]) -> usize {
    let mut k = before.len();
    while k >= 2
        && before[k - 1].kind == TokenKind::Whitespace
        && before[k - 1].span.text(src).matches('\n').count() == 1
        && before[k - 2].kind == TokenKind::Comment
    {
        k -= 2;
    }
    k
}

/// `a; b` at the top level is two items, as two lines would be: the `;` and the trivia
/// around it go to the file between them. A `;` inside a block stays in it.
fn split_semis(item: GreenNode) -> Vec<GreenElement> {
    let kids = item.children();
    let semi =
        |e: &GreenElement| matches!(e, GreenElement::Token(t) if t.kind() == TokenKind::Semi);
    let trivia = |e: &GreenElement| matches!(e, GreenElement::Token(t) if t.kind().is_trivia());
    let node = |e: &GreenElement| matches!(e, GreenElement::Node(_));
    let splits =
        |k: usize| semi(&kids[k]) && kids[k + 1..].iter().any(node) && kids[..k].iter().any(node);
    if !(0..kids.len()).any(splits) {
        return vec![GreenElement::Node(item)];
    }
    let (mut out, mut cur) = (Vec::new(), Vec::new());
    for (k, e) in kids.iter().enumerate() {
        if splits(k) {
            out.push(GreenElement::Node(GreenNode::new(
                NodeKind::Item,
                std::mem::take(&mut cur),
            )));
            out.push(e.clone());
        } else if cur.is_empty() && trivia(e) && !out.is_empty() {
            out.push(e.clone());
        } else {
            cur.push(e.clone());
        }
    }
    out.push(GreenElement::Node(GreenNode::new(NodeKind::Item, cur)));
    out
}

/// The tree of `src`. Total: any text gives a tree whose text is `src`.
/// Each item is parsed on its own (`split_items`), and the file holds the
/// trivia between items.
pub fn parse(src: &str) -> SyntaxFile {
    let mut file = parse_unchecked(src);
    keep_fixes_that_parse(src, &mut file.diagnostics);
    file
}

/// `src`'s tree alone, for a reader that publishes no diagnostics: [`parse`] without checking
/// fixes, which reparses the file.
pub fn tree(src: &str) -> SyntaxNode {
    parse_unchecked(src).root
}

/// The tree of one top-level item read from its text alone: the `Item` node [`parse`] gives it
/// in its file, or none if `text` is not exactly one item. A library item is read back this way
/// from its text, never by parsing its file (std-artifact.md section 4).
pub fn parse_item(text: &str) -> Option<GreenNode> {
    let root = parse_unchecked(text).root;
    let mut items = root.children().filter(|n| n.kind() == NodeKind::Item);
    match (items.next(), items.next()) {
        (Some(item), None) if item.span() == root.span() => Some(item.green().clone()),
        (Some(_), _) | (None, _) => None,
    }
}

/// Keeps the fixes that leave `src` with fewer diagnostics, so every fix offered parses
/// (editor/testing.md 6): a never-closed bracket's candidate closers are guesses only types
/// can choose, and a construct's own repair can miss the layout around it (`and` ending a
/// line, where `,` would end the header). Each check reparses the file, so checks stop after
/// [`CHECKED_BYTES`] of reparsing: a file broken in many places is offered fixes for its first
/// places, at a cost that does not grow with how many there are.
fn keep_fixes_that_parse(src: &str, diagnostics: &mut [Diagnostic]) {
    let before = diagnostics.len();
    let mut left = CHECKED_BYTES;
    for d in diagnostics.iter_mut() {
        d.fixes.retain(|f| {
            let Some(rest) = left.checked_sub(src.len()) else {
                return false;
            };
            left = rest;
            parse_unchecked(&applied(src, f)).diagnostics.len() < before
        });
    }
}

/// How much source a file's parse reparses checking its fixes, at most.
const CHECKED_BYTES: usize = 1 << 20;

/// `src` with `fix`'s edits made.
fn applied(src: &str, fix: &Fix) -> String {
    let mut edits: Vec<&(Span, String)> = fix.edits.iter().collect();
    edits.sort_by_key(|(s, _)| std::cmp::Reverse(s.start));
    let mut out = src.to_string();
    for (s, text) in edits {
        out.replace_range(s.start as usize..s.end as usize, text);
    }
    out
}

fn parse_unchecked(src: &str) -> SyntaxFile {
    let lexed = lex(src);
    let items = split_items(&lexed.tokens);
    let tokens = lexed.lossless(src);
    let mut diagnostics = lexed.diagnostics;
    let mut b = GreenBuilder::default();
    b.start_node(NodeKind::File);
    let push = |b: &mut GreenBuilder, t: &Token| b.token(t.kind, t.span.text(src));
    // `at` indexes the lossless tokens; `next` counts the significant ones
    // before it, as `split_items` does.
    let (mut at, mut next) = (0usize, 0usize);
    let mut advance = |at: &mut usize, until: &dyn Fn(usize, &Token) -> bool| {
        while *at < tokens.len() && !until(next, &tokens[*at]) {
            next += usize::from(!tokens[*at].kind.is_trivia());
            *at += 1;
        }
    };
    for item in &items {
        let (first, last) = item.tokens;
        let start = at;
        advance(&mut at, &|next, t| next >= first && !t.kind.is_trivia());
        let docs = start + attached_comments(src, &tokens[start..at]);
        for t in &tokens[start..docs] {
            push(&mut b, t);
        }
        advance(&mut at, &|next, _| next >= last);
        let (green, errors) = crate::parser::parse_item(src, &tokens[docs..at]);
        for part in split_semis(green) {
            match part {
                GreenElement::Node(n) => b.node(n),
                GreenElement::Token(t) => b.token(t.kind(), t.text()),
            }
        }
        diagnostics.extend(errors);
    }
    for t in &tokens[at..] {
        push(&mut b, t);
    }
    b.finish_node();
    SyntaxFile {
        root: SyntaxNode::new_root(b.finish()),
        diagnostics,
    }
}
