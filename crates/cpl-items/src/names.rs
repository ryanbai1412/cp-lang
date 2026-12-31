//! `names(item)`: each declaration name an item writes and the declaration it names
//! (editor/resolution.md §1, §2a). Read from syntax alone, so a broken body keeps them.
use cpl_base::ids::{DeclKey, ItemId, ItemPath, Span};
use cpl_syntax::{ast, ast::AstNode, SyntaxNode, SyntaxToken, TokenKind};

/// A declaration name token, relative to its item, and the declaration it names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub at: Span,
    /// Start of the declaration, including decorators, for reading its doc comment.
    pub start: u32,
    pub decl: DeclKey,
}

/// Each declaration name `item` writes, in source order: its own, its fields', variants',
/// methods' and parameters'. A missing name is left out; its neighbours are not.
pub fn names(id: &ItemId, item: &ast::Item) -> Vec<Named> {
    use ast::Decl as D;
    let mut out = Vec::new();
    let Some(decl) = item.decl() else {
        return out;
    };
    let (variants, fields, block) = match &decl {
        D::Fn(f) => {
            func(&mut out, (&id.module, &id.name), f, &mut Vec::new());
            return out;
        }
        D::Struct(s) => (Vec::new(), s.fields(), s.members()),
        D::Enum(e) => (e.variants(), Vec::new(), e.members()),
        D::Trait(t) => (Vec::new(), t.fields(), t.members()),
        D::Context(c) => (Vec::new(), c.fields(), c.members()),
        D::Impl(i) => (Vec::new(), Vec::new(), i.members()),
        D::TypeAlias(_) | D::Const(_) | D::Domain(_) => (Vec::new(), Vec::new(), None),
        D::Mod(_) | D::Extern(_) | D::Use(_) => return out,
    };
    let owner = ItemPath::new(&id.module, &id.name, None);
    if !matches!(decl, D::Impl(_)) {
        push(&mut out, decl.syntax(), item.name(), |_| {
            DeclKey::Item(owner.clone())
        });
    }
    let generics = match &decl {
        D::Struct(s) => s.generics(),
        D::Enum(e) => e.generics(),
        D::Trait(t) => t.generics(),
        D::Impl(i) => i.generics(),
        D::TypeAlias(a) => a.generics(),
        D::Fn(_) | D::Context(_) | D::Const(_) | D::Domain(_) => None,
        D::Mod(_) | D::Extern(_) | D::Use(_) => None,
    };
    generic_params(&mut out, &owner, generics);
    for v in &variants {
        push(&mut out, v.syntax(), v.name(), |name| DeclKey::Variant {
            owner: owner.clone(),
            name,
        });
        // A payload's field is the enum's: `i` of `M(i: Int)` is what `M(i: 1)` labels.
        for f in v.fields() {
            push(&mut out, f.syntax(), f.name(), |name| DeclKey::Field {
                owner: owner.clone(),
                name,
            });
        }
    }
    let ctx = matches!(decl, D::Context(_));
    for f in &fields {
        push(&mut out, f.syntax(), f.name(), |name| match ctx {
            true => DeclKey::CtxField {
                ctx: owner.clone(),
                name,
            },
            false => DeclKey::Field {
                owner: owner.clone(),
                name,
            },
        });
    }
    for c in block.iter().flat_map(|m| m.consts()) {
        push(&mut out, c.syntax(), c.name(), |name| {
            let path = format!("{}.{name}", id.name);
            DeclKey::Item(ItemPath::new(&id.module, &path, None))
        });
    }
    let mut before = Vec::new();
    for f in block.iter().flat_map(|m| m.fns()) {
        if let Some(t) = f.name() {
            let name = format!("{}.{}", id.name, t.text());
            func(&mut out, (&id.module, &name), &f, &mut before);
        }
    }
    out.sort_by_key(|n| (n.at.start, n.at.end));
    out
}

/// Fn `f`, named `name` in `module`, and its parameters, `self` too, which its path's arity
/// does not count. `before` holds the paths of the fns written before it in its block: an
/// overload with as many parameters, `last(self)` beside `last(mut self)`, is told apart by
/// its `nth`, as `fn_path` tells it.
fn func(
    out: &mut Vec<Named>,
    (module, name): (&str, &str),
    f: &ast::FnDecl,
    before: &mut Vec<ItemPath>,
) {
    let is_self = |p: &ast::Param| p.name().is_some_and(|t| t.kind() == TokenKind::SelfKw);
    let params: Vec<ast::Param> = f.params().iter().flat_map(|l| l.params()).collect();
    let arity = params.iter().filter(|p| !is_self(p)).count();
    let mut path = ItemPath::new(module, name, Some(arity as u32));
    path.nth = before.iter().filter(|&p| *p == path).count() as u32;
    before.push(ItemPath::new(module, name, Some(arity as u32)));
    push(out, f.syntax(), f.name(), |_| DeclKey::Item(path.clone()));
    generic_params(out, &path, f.generics());
    for p in &params {
        push(out, p.syntax(), p.name(), |name| DeclKey::Param {
            fn_: path.clone(),
            name,
        });
    }
}

/// The type parameters `generics` writes, each `item`'s.
fn generic_params(out: &mut Vec<Named>, item: &ItemPath, generics: Option<ast::GenericParams>) {
    for g in generics.iter().flat_map(|g| g.params()) {
        push(out, g.syntax(), g.name(), |name| DeclKey::Generic {
            item: item.clone(),
            name,
        });
    }
}

/// `token`, where it is written, naming what `decl` makes of its text.
fn push(
    out: &mut Vec<Named>,
    node: &SyntaxNode,
    token: Option<SyntaxToken>,
    decl: impl FnOnce(String) -> DeclKey,
) {
    if let Some(t) = token {
        out.push(Named {
            at: t.span(),
            start: node.span().start,
            decl: decl(t.text().to_string()),
        });
    }
}
