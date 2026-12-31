//! What the syntax says at a cursor: whether a value may go where no name is written, and
//! whether a type goes there (editor/features/complete.md). Each reads the file's memoized
//! parse (`host::tree`), never parsing the text again.
use cpl_diag::Span;
use cpl_syntax::{NodeKind, SyntaxNode, SyntaxToken, TokenKind};

/// A file's memoized parse, as the cursor reads it: `host::tree` makes one.
pub struct Tree(pub(crate) SyntaxNode);

impl Tree {
    /// The cursor's view of `root`, a file's memoized parse (`host::tree`).
    pub fn new(root: SyntaxNode) -> Tree {
        Tree(root)
    }
}

/// Whether a value may go at byte `at` of `text` with nothing written there but blanks: after a
/// token that wants a value on its right (an operator, `if`, `return`, `=>`, an open bracket or
/// `,` of an expression), after the `:` of a one-line body, or at the start of a statement line.
pub fn value_may_start(tree: &Tree, text: &str, at: u32) -> bool {
    let root = &tree.0;
    let written = |t: &SyntaxToken| !t.kind().is_trivia() && !t.text().trim().is_empty();
    let before = (root.tokens())
        .take_while(|t| t.span().end <= at)
        .filter(written)
        .last();
    let gap = before.as_ref().map_or(text.get(..at as usize), |b| {
        text.get(b.span().end as usize..at as usize)
    });
    let Some(gap) = gap.filter(|g| g.trim().is_empty()) else {
        return false;
    };
    let Some(before) = before else {
        return true;
    };
    match gap.contains('\n') {
        true => statement_starts(text, &before, at),
        false => wants_value(&before),
    }
}

/// What comes after the name being written at a cursor, on the same line (complete.md §5): what
/// a type's name written there would be. Only a call or a path makes a type's name a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Follows {
    /// `(`: a call, which builds or converts to a type (R02.6.3, R07.8.1).
    Call,
    /// `.`: a path into a type, its statics or variants.
    Path,
    /// Nothing more on the line: the name's use is still being written.
    End,
    /// Any other token: the name is a whole value there.
    Other,
}

/// What follows the name being written at byte `at` of `text`, past the rest of its word.
pub fn after_name(tree: &Tree, text: &str, at: u32) -> Follows {
    let root = &tree.0;
    let next = (root.tokens())
        .filter(|t| t.span().start >= at)
        .find(written);
    let Some(next) = next else {
        return Follows::End;
    };
    let gap = text.get(at as usize..next.span().start as usize);
    if gap.is_none_or(|g| g.contains('\n')) {
        return Follows::End;
    }
    let kind = next.kind();
    if kind == TokenKind::LParen {
        Follows::Call
    } else if kind == TokenKind::Dot {
        Follows::Path
    } else {
        Follows::Other
    }
}

/// Whether token `t`, last before a blank on its line, wants a value after it.
fn wants_value(t: &SyntaxToken) -> bool {
    use TokenKind as T;
    let parent = t.parent().kind();
    let opener = matches!(t.kind(), T::LParen | T::LBracket | T::LBrace | T::Comma);
    (operator(t.kind()) && !types_or_decls(parent))
        || (opener && holds_values(parent))
        || (t.kind() == T::Colon && opens_body(parent))
}

/// Whether a token of kind `k` takes a value on its right.
fn operator(k: TokenKind) -> bool {
    use TokenKind as T;
    matches!(
        k,
        T::Eq
            | T::OpEq
            | T::EqEq
            | T::NotEq
            | T::Lt
            | T::LtEq
            | T::Gt
            | T::GtEq
            | T::Spaceship
            | T::Plus
            | T::Minus
            | T::Star
            | T::StarStar
            | T::Slash
            | T::Percent
            | T::Caret
            | T::Amp
            | T::Pipe
            | T::Tilde
            | T::Bang
            | T::Shl
            | T::Shr
            | T::QuestionQuestion
            | T::DotDot
            | T::DotDotEq
            | T::FatArrow
            | T::And
            | T::Or
            | T::Not
            | T::If
            | T::Elif
            | T::While
            | T::Return
            | T::In
            | T::Assert
            | T::Yield
    )
}

/// Whether a node of kind `k` holds values between its brackets and commas.
fn holds_values(k: NodeKind) -> bool {
    use NodeKind as N;
    matches!(
        k,
        N::ArgList
            | N::Arg
            | N::ListExpr
            | N::TupleExpr
            | N::ParenExpr
            | N::IndexExpr
            | N::IndexList
            | N::MapExpr
            | N::TableExpr
            | N::Dims
    )
}

/// Whether the `:` of a node of kind `k` may open a body or a value on its line.
fn opens_body(k: NodeKind) -> bool {
    use NodeKind as N;
    matches!(
        k,
        N::Block
            | N::IfStmt
            | N::IfExpr
            | N::ElifClause
            | N::ElseClause
            | N::WhileStmt
            | N::ForStmt
            | N::MatchArm
            | N::Arg
            | N::RecordField
            | N::MapEntry
    )
}

/// Whether a node of kind `k` is a type or a declaration, whose operators take no value.
fn types_or_decls(k: NodeKind) -> bool {
    use NodeKind as N;
    matches!(
        k,
        N::GenericArgs
            | N::GenericParams
            | N::GenericParam
            | N::TypeAlias
            | N::EnumDecl
            | N::Variant
            | N::Bound
            | N::WhereClause
            | N::WherePred
            | N::PathType
            | N::ArrayType
            | N::TupleType
            | N::RecordType
            | N::FnType
            | N::OptionalType
            | N::UseDecl
    )
}

/// Whether a line indented as `at` is, after token `t`, starts a statement: not a member line
/// of a struct, enum, trait or impl that holds it.
fn statement_starts(text: &str, t: &SyntaxToken, at: u32) -> bool {
    let column = |p: u32| p - text[..p as usize].rfind('\n').map_or(0, |n| n as u32 + 1);
    let here = column(at);
    let holder = t.parent().ancestors().find(|n| {
        let decl = matches!(
            n.kind(),
            NodeKind::FnDecl
                | NodeKind::StructDecl
                | NodeKind::EnumDecl
                | NodeKind::TraitDecl
                | NodeKind::ImplDecl
                | NodeKind::ContextDecl
                | NodeKind::ModDecl
                | NodeKind::ExternDecl
                | NodeKind::LawDecl
        );
        decl && column(n.span().start) < here
    });
    holder.is_none_or(|n| n.kind() == NodeKind::FnDecl)
}

/// The bare name being written at byte `at` of `text`, from its start to `at`: an identifier
/// the syntax reads as a value's name (`NameRef`), for when the checker recorded none there, as
/// in a statement cut off at the end of the file.
pub fn bare_name_at(tree: &Tree, at: u32) -> Option<Span> {
    let root = &tree.0;
    let touches = |t: &SyntaxToken| t.span().start <= at && at <= t.span().end;
    let name = (root.tokens()).find(|t| t.kind() == TokenKind::Ident && touches(t))?;
    let path = name.parent();
    let first = path.tokens().find(written).map(|f| f.span()) == Some(name.span());
    let named =
        path.kind() == NodeKind::NameRef || (path.kind() == NodeKind::PathType && sizes(&path));
    (named && first).then(|| Span::new(name.span().start, at))
}

/// A prefix that currently parses as an entire statement, not a name inside one.
pub(crate) fn statement_name(tree: &Tree, range: Span) -> bool {
    let Some(name) = tree
        .0
        .tokens()
        .find(|t| t.span() == range && t.kind() == TokenKind::Ident)
    else {
        return false;
    };
    let path = name.parent();
    path.kind() == NodeKind::NameRef
        && path
            .parent()
            .is_some_and(|p| p.kind() == NodeKind::ExprStmt)
}

/// Whether type `path` is written as an array's size, `[n]` or `[I]`: a value or a domain.
fn sizes(path: &SyntaxNode) -> bool {
    path.parent().is_some_and(|d| d.kind() == NodeKind::Dims)
}

/// The type parameters around an array's size at byte `at`, innermost first (`D` for
/// `[D]Int` in `fn f<D: Domain>(..)`): a size is a value or a domain, and a domain may be one
/// of them. None elsewhere.
pub fn size_generics(tree: &Tree, at: u32) -> Vec<String> {
    let root = &tree.0;
    let before = (root.tokens())
        .take_while(|t| t.span().start < at)
        .filter(written)
        .last();
    let dims = before.and_then(|t| {
        (t.parent().ancestors()).find(|n| n.kind() == NodeKind::Dims && n.span().start < at)
    });
    dims.map_or_else(Vec::new, |d| generics(&d))
}

/// A generic call's type argument being written at byte `at`, which the syntax reads as a
/// comparison until its `>` (`Set<|`, `read<In|`, `Map<Int, |`): the name before the `<`, and
/// the type position. Whether that name names a type or a fn, as it must, is the index's to say.
pub fn type_args_at(tree: &Tree, text: &str, at: u32) -> Option<(Span, TypeAt)> {
    match qualified_at(tree, text, at)? {
        Qualified::Args(name, ty) => Some((name, ty)),
        Qualified::Member(..) => None,
    }
}

pub(crate) enum Qualified {
    Args(Span, TypeAt),
    Member(Span, Span, Option<Vec<String>>),
}

/// A prefix after a name and `<` or `.`, even before the enclosing type is complete.
pub(crate) fn qualified_at(tree: &Tree, text: &str, at: u32) -> Option<Qualified> {
    let root = &tree.0;
    let mut before = (root.tokens())
        .take_while(|t| t.span().start < at)
        .filter(written)
        .collect::<Vec<_>>()
        .into_iter()
        .rev();
    let mut lt = before.next()?;
    let typed = lt.kind() == TokenKind::Ident && lt.span().end >= at;
    let range = if typed {
        let start = lt.span().start;
        lt = before.next()?;
        Span::new(start, at)
    } else if text
        .get(lt.span().end as usize..at as usize)?
        .trim()
        .is_empty()
    {
        Span::new(at, at)
    } else {
        return None;
    };
    if lt.kind() == TokenKind::Dot && lt.span().end == range.start {
        let base = before.next()?;
        let path = base.parent();
        if base.kind() != TokenKind::Ident
            || !matches!(path.kind(), NodeKind::NameRef | NodeKind::PathType)
        {
            return None;
        }
        let params = (path.kind() == NodeKind::PathType
            && path
                .tokens()
                .find(written)
                .is_some_and(|t| t.span() == base.span()))
        .then(|| generics(&path));
        return Some(Qualified::Member(base.span(), range, params));
    }
    if lt.kind() == TokenKind::Comma {
        lt = opening_lt(&mut before)?;
    }
    let name = before.next()?;
    let callee = name.kind() == TokenKind::Ident && name.parent().kind() == NodeKind::NameRef;
    (lt.kind() == TokenKind::Lt && callee).then(|| {
        let generics = generics(&lt.parent());
        Qualified::Args(
            name.span(),
            TypeAt {
                slot: TypeSlot::Type,
                range,
                generics,
            },
        )
    })
}

/// Back from the `,` before a later type argument, past the arguments before it, to the `<`
/// that opens them; none when a token no type argument holds comes first.
fn opening_lt(before: &mut impl Iterator<Item = SyntaxToken>) -> Option<SyntaxToken> {
    use TokenKind as K;
    let (mut angle, mut nest) = (0i32, 0i32);
    for t in before {
        let k = t.kind();
        if k == K::Lt && angle == 0 && nest == 0 {
            return Some(t);
        }
        if k == K::Lt {
            angle -= 1;
        } else if k == K::Gt {
            angle += 1;
        } else if k == K::Shr {
            angle += 2;
        } else if matches!(k, K::RParen | K::RBracket) {
            nest += 1;
        } else if matches!(k, K::LParen | K::LBracket) {
            nest -= 1;
        } else if !matches!(
            k,
            K::Ident | K::Int | K::Comma | K::Question | K::Dot | K::DotDot | K::DotDotEq
        ) {
            return None;
        }
        if angle < 0 || nest < 0 {
            return None;
        }
    }
    None
}

/// What a type position takes: any type, or a trait in a bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeSlot {
    Type,
    Bound,
}

/// A type position at a cursor: what it takes, the name written there so far, and the type
/// parameters of the declarations around it, innermost first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeAt {
    pub slot: TypeSlot,
    pub range: Span,
    pub generics: Vec<String>,
}

/// The type position at byte `at` of `text`: in the first name of a written type (`Fo` of
/// `x: Fo`, never `B` of `a.B`), or with only blanks after a token a type follows (`x: `,
/// `-> `, `List<`, `?`, a bound's `T: ` or `+ `, `impl `, `for `).
pub fn type_at(tree: &Tree, text: &str, at: u32) -> Option<TypeAt> {
    let root = &tree.0;
    let touches = |t: &SyntaxToken| t.span().start <= at && at <= t.span().end;
    let touching = (root.tokens()).find(|t| t.kind() == TokenKind::Ident && touches(t));
    let (slot, range, from) = match touching {
        Some(t) => {
            let path = t.parent();
            let first = path.tokens().find(written).map(|f| f.span());
            if path.kind() != NodeKind::PathType || first != Some(t.span()) || sizes(&path) {
                return None;
            }
            let bound = path.parent().is_some_and(|b| b.kind() == NodeKind::Bound);
            let slot = if bound {
                TypeSlot::Bound
            } else {
                TypeSlot::Type
            };
            (slot, Span::new(t.span().start, at), path)
        }
        None => {
            let before = (root.tokens())
                .take_while(|t| t.span().end <= at)
                .filter(written)
                .last()?;
            let gap = text.get(before.span().end as usize..at as usize)?;
            if !gap.trim().is_empty() {
                return None;
            }
            (follows(&before)?, Span::new(at, at), before.parent())
        }
    };
    Some(TypeAt {
        slot,
        range,
        generics: generics(&from),
    })
}

fn written(t: &SyntaxToken) -> bool {
    !t.kind().is_trivia() && !t.text().trim().is_empty()
}

/// What follows token `t` when it ends a declaration's text so far, if a type does.
fn follows(t: &SyntaxToken) -> Option<TypeSlot> {
    use NodeKind as N;
    use TokenKind as T;
    let at = (t.kind(), t.parent().kind());
    let ty = matches!(
        at,
        (
            T::Colon,
            N::Param | N::LetStmt | N::FieldDecl | N::RecordTypeField
        ) | (T::Eq, N::TypeAlias)
            | (T::Arrow, N::RetType)
            | (T::RBracket, N::Dims)
            | (T::Lt | T::Comma, N::GenericArgs)
            | (T::LParen | T::Comma, N::TupleType)
            | (T::Question, N::OptionalType)
            | (T::For, N::ImplDecl)
    );
    let bound = matches!(
        at,
        (T::Colon, N::GenericParam) | (T::Plus, N::Bound) | (T::Impl, N::ImplDecl)
    );
    match (ty, bound) {
        (true, _) => Some(TypeSlot::Type),
        (false, true) => Some(TypeSlot::Bound),
        (false, false) => None,
    }
}

/// The type parameters `fn f<T>`, `struct S<T>` and `impl<T>` declare around `node`, innermost
/// first, each once.
fn generics(node: &SyntaxNode) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for decl in node.ancestors() {
        let params = decl
            .children()
            .filter(|c| c.kind() == NodeKind::GenericParams);
        let names = (params.flat_map(|ps| ps.children().collect::<Vec<_>>()))
            .filter(|p| p.kind() == NodeKind::GenericParam)
            .filter_map(|p| p.children().find(|n| n.kind() == NodeKind::Name))
            .filter_map(|n| n.tokens().find(|t| t.kind() == TokenKind::Ident));
        for n in names {
            if !out.iter().any(|o| o == n.text()) {
                out.push(n.text().to_string());
            }
        }
    }
    out
}
