//! What each name of a file is, and where it reads a contextual word as a keyword, for
//! semantic tokens (editor/features/structure.md §1).
use cpl_diag::Span;
use cpl_driver::host::{self, Binding, DeclKey, OfferKind};
use cpl_syntax::ast::{AstNode, LetStmt};

/// The type from hover, just after each name bound by an unannotated let or var.
/// Only visit names inside the patterns, not the initializer or nested bodies.
pub fn inlay_hints(tree: &crate::Tree, index: &host::Index, range: Span) -> Vec<(u32, String)> {
    let mut hints = Vec::new();
    for stmt in tree.0.descendants().filter_map(LetStmt::cast) {
        if stmt.ty().is_some() || stmt.value().is_none() {
            continue;
        }
        for pattern in stmt.patterns() {
            let span = pattern.syntax().span();
            let first = index.names.partition_point(|n| n.at.start < span.start);
            for name in index.names[first..]
                .iter()
                .take_while(|n| n.at.start < span.end)
            {
                if name.declares
                    && name.binding.is_some()
                    && range.contains(Span::point(name.at.end))
                {
                    if let Some(ty) = name.shown.as_ref().and_then(|s| s.ty.as_ref()) {
                        hints.push((name.at.end, format!(": {ty}")));
                    }
                }
            }
        }
    }
    hints
}

/// What a name names, as `lsp.md` §8's legend says it, or a contextual word read as a keyword.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TokenKind {
    /// A contextual word the syntax reads as a keyword, as `repeat` of `repeat n:`; the reserved
    /// words are the editor grammar's to color.
    Keyword,
    Type,
    Function,
    Method,
    Property,
    Variable,
    Parameter,
    EnumMember,
    Domain,
    TypeParameter,
    Namespace,
    /// A decorator's name: `memo` of `@memo(array)`.
    Decorator,
}

/// How a name names it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct TokenMods {
    /// It is the declaration's own name.
    pub declaration: bool,
    /// A variable `let` bound: never assigned again.
    pub readonly: bool,
    /// A variable `var` declared.
    pub mutable: bool,
    /// What it names, std declares.
    pub default_library: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Highlight {
    pub range: Span,
    pub kind: TokenKind,
    pub mods: TokenMods,
}

/// Each name the index resolves and each contextual word read as a keyword, in order and never
/// overlapping; an unresolved name has none.
pub fn highlights(index: &host::Index) -> Vec<Highlight> {
    let names = (index.names.iter()).filter_map(|n| {
        let kind = n.decl.as_ref().and_then(|k| kind(k, n.item_kind))?;
        let mods = TokenMods {
            declaration: n.declares,
            readonly: n.binding == Some(Binding::Let),
            mutable: n.binding == Some(Binding::Var),
            default_library: n.std,
        };
        Some(Highlight {
            range: n.at,
            kind,
            mods,
        })
    });
    let keywords = index.keywords.iter().map(|&range| Highlight {
        range,
        kind: TokenKind::Keyword,
        mods: TokenMods::default(),
    });
    let mut all: Vec<Highlight> = names.chain(keywords).collect();
    all.sort_by_key(|h| h.range.start);
    let mut out: Vec<Highlight> = Vec::with_capacity(all.len());
    for h in all {
        if !out.last().is_some_and(|l| h.range.start < l.range.end) {
            out.push(h);
        }
    }
    out
}

fn offered(item: OfferKind) -> TokenKind {
    match item {
        OfferKind::Fn => TokenKind::Function,
        OfferKind::Method => TokenKind::Method,
        OfferKind::Struct
        | OfferKind::Enum
        | OfferKind::Trait
        | OfferKind::Alias
        | OfferKind::Prim => TokenKind::Type,
        OfferKind::Domain => TokenKind::Domain,
        OfferKind::Variant => TokenKind::EnumMember,
        OfferKind::Field => TokenKind::Property,
        OfferKind::Const | OfferKind::Context => TokenKind::Variable,
    }
}

fn kind(key: &DeclKey, item: Option<OfferKind>) -> Option<TokenKind> {
    Some(match key {
        DeclKey::Item(_) => offered(item?),
        // A body's own type is a local its fact says is a type.
        DeclKey::Local { .. } => item.map_or(TokenKind::Variable, offered),
        DeclKey::TopValue { .. } => TokenKind::Variable,
        DeclKey::Param { .. } => TokenKind::Parameter,
        DeclKey::Field { .. } | DeclKey::CtxField { .. } => TokenKind::Property,
        DeclKey::Variant { .. } => TokenKind::EnumMember,
        DeclKey::Generic { .. } => TokenKind::TypeParameter,
        DeclKey::Domain { .. } | DeclKey::Owned { .. } => TokenKind::Domain,
        DeclKey::Module(_) | DeclKey::Root(_) => TokenKind::Namespace,
        DeclKey::Decorator(_) => TokenKind::Decorator,
        DeclKey::Label { .. } => return None,
    })
}
