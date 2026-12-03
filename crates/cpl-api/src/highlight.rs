//! What each name of a file is, for semantic tokens (editor/features/structure.md §1).
use cpl_diag::Span;
use cpl_driver::host::{self, Binding, DeclKey, OfferKind};

/// What a name names, as `lsp.md` §8's legend says it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TokenKind {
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

/// Each name the index resolves, in order and never overlapping; an unresolved name has none.
pub(crate) fn highlights(index: &host::Index) -> Vec<Highlight> {
    let mut out: Vec<Highlight> = Vec::new();
    for n in &index.names {
        let Some(kind) = n.decl.as_ref().and_then(|k| kind(k, n.item_kind)) else {
            continue;
        };
        if out.last().is_some_and(|h| n.at.start < h.range.end) {
            continue;
        }
        let mods = TokenMods {
            declaration: n.declares,
            readonly: n.binding == Some(Binding::Let),
            mutable: n.binding == Some(Binding::Var),
            default_library: n.std,
        };
        out.push(Highlight {
            range: n.at,
            kind,
            mods,
        });
    }
    out
}

fn kind(key: &DeclKey, item: Option<OfferKind>) -> Option<TokenKind> {
    Some(match key {
        DeclKey::Item(_) => match item? {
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
            OfferKind::Const => TokenKind::Variable,
        },
        DeclKey::TopValue { .. } | DeclKey::Local { .. } => TokenKind::Variable,
        DeclKey::Param { .. } => TokenKind::Parameter,
        DeclKey::Field { .. } | DeclKey::CtxField { .. } => TokenKind::Property,
        DeclKey::Variant { .. } => TokenKind::EnumMember,
        DeclKey::Generic { .. } => TokenKind::TypeParameter,
        DeclKey::Module(_) => TokenKind::Namespace,
        DeclKey::Label { .. } => return None,
    })
}
