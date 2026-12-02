//! What tools read of a checked program (contract 9): the items it names, its expressions'
//! types, and its units, each through the Scope and Signatures views.

use crate::{check, decls, modules, ty, Diag, Front};
use cpl_next_base::ids::{ItemId, SourceId};
use std::collections::HashMap;

/// An item a program can name, as hover and definition show it (contract 9), read through the
/// Scope and Signatures views.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// The module it is declared in.
    pub module: String,
    /// Where its declaration is in that module's text.
    pub span: cpl_diag::Span,
    /// The 1-based line its declaration starts on.
    pub line: u32,
    /// Its first line past any decorators, as written, less a trailing `:`:
    /// `fn twice(n: Int) -> Int`.
    pub head: String,
    /// The `///` comment above it, past its decorators.
    pub doc: Option<String>,
    /// Whether it is a fn, so `head` is its signature.
    pub function: bool,
}

/// The item whose declaration starts at `at`.
fn item_of(f: &Front, at: &SourceId, function: bool) -> Item {
    let text = f.loaded.text_of(at);
    let span = text.span(at);
    let (line, col) = text.line_col(span.start);
    let from = (span.start + 1 - col) as usize;
    let head = (text.text[from..].lines())
        .find(|l| !l.trim_start().starts_with('@'))
        .unwrap_or("")
        .trim_end()
        .trim_end_matches(':')
        .to_string();
    let doc = cpl_next_syntax::doc::doc_above(&text.text, span.start as usize);
    Item {
        module: text.name.clone(),
        span,
        line,
        head,
        doc: (!doc.is_empty()).then_some(doc),
        function,
    }
}

fn item_start(item: &ItemId) -> SourceId {
    item.at(cpl_diag::Span::new(0, 0))
}

/// Each name the program's module scope gives an item with a declaration, and that item.
pub(crate) fn items(f: &Front) -> HashMap<String, Item> {
    use cpl_next_decls::views::TypeTables;
    let declared = |named: decls::Named| -> Option<SourceId> {
        Some(match named {
            decls::Named::Fn(id) => f.d.f(id).span.clone(),
            decls::Named::Struct(id) => item_start(&f.d.s(id).item),
            decls::Named::Alias(id) => f.d.alias(id).at.clone(),
            decls::Named::Const(id) => item_start(&f.d.consts[id].item),
            decls::Named::Trait(_)
            | decls::Named::Refused(_)
            | decls::Named::Context(_)
            | decls::Named::Module(_) => return None,
        })
    };
    let program = f.d.program;
    (f.d.views[program.0].iter())
        .filter_map(|(name, x)| {
            let at = declared(*x)?;
            let function = matches!(x, decls::Named::Fn(_));
            Some((f.d.text(*name).to_string(), item_of(f, &at, function)))
        })
        .collect()
}

/// An expression of the program's own text, by its span, and its type.
pub(crate) struct TypedAt {
    pub(crate) span: cpl_diag::Span,
    ty: ty::Ty,
    /// The type parameters in scope where it is.
    generics: Vec<cpl_next_decls::sym::Sym>,
}

/// Each expression the program's own text holds.
pub(crate) fn types(f: &Front) -> Vec<TypedAt> {
    use cpl_next_decls::views::Items;
    let mut out = Vec::new();
    // A typed expression's span is from the start of the item it is in.
    let mut add = |item: &ItemId, generics: &[cpl_next_decls::sym::Sym], e: &check::TExpr| {
        let at = item.at(e.span);
        out.push(TypedAt {
            span: f.loaded.text_of(&at).span(&at),
            ty: e.ty.clone(),
            generics: generics.to_vec(),
        });
    };
    let ours = |item: &ItemId| (*item.module == *modules::PROGRAM).then(|| item.clone());
    // Each run of top-level statements follows the `Item` naming the item it is from.
    let mut item = None;
    for s in f.t.stmts() {
        match (s, &item) {
            (check::TStmt::Item(it), _) => item = ours(it),
            (s, Some(it)) => s.each(&mut |e| add(it, &[], e)),
            (_, None) => {}
        }
    }
    for (id, a) in &f.fn_bodies {
        let fd = Items::f(&*f.d, *id);
        if let Some(it) = ours(&fd.span.item) {
            a.typed.body.each(&mut |e| add(&it, &fd.generics, e));
        }
    }
    out
}

/// The type of an expression, as tools read it (contract 9): it names no std type, since
/// std's types are ordinary declarations a tool reaches through [`Type::decl`].
#[derive(Clone, Copy)]
pub struct Type<'s> {
    front: &'s Front,
    pub(crate) ty: &'s ty::Ty,
    generics: &'s [cpl_next_decls::sym::Sym],
}

impl<'s> Type<'s> {
    pub(crate) fn new(front: &'s Front, at: &'s TypedAt) -> Type<'s> {
        Type {
            front,
            ty: &at.ty,
            generics: &at.generics,
        }
    }

    /// What it is past a lend, which a value's type does not show.
    fn shown(&self) -> &'s ty::Ty {
        let mut ty = self.ty;
        while let ty::Ty::Lent(inner) = ty {
            ty = inner;
        }
        ty
    }

    /// As a diagnostic writes it.
    pub fn text(&self) -> String {
        let f = self.front;
        check::show_ty(
            &*f.d,
            f.d.roles.option,
            &f.domains,
            self.generics,
            &|t| t.clone(),
            self.ty,
        )
    }

    /// An integer's ends, `None` where it has none the checker knows.
    pub fn range(&self) -> Option<(Option<i64>, Option<i64>)> {
        match self.shown() {
            ty::Ty::Range(lo, hi) => Some((Some(*lo), Some(*hi))),
            ty::Ty::Int | ty::Ty::RangeOf(_) | ty::Ty::AnyRange(_) | ty::Ty::RangeTo(..) => {
                Some((None, None))
            }
            ty::Ty::RangeEnds { .. }
            | ty::Ty::Const(_)
            | ty::Ty::Bool
            | ty::Ty::Char
            | ty::Ty::U64
            | ty::Ty::I128
            | ty::Ty::F64
            | ty::Ty::Unit
            | ty::Ty::Raw(_)
            | ty::Ty::Ref(_)
            | ty::Ty::Lent(_)
            | ty::Ty::Struct(..)
            | ty::Ty::Fn(..)
            | ty::Ty::Mut(_)
            | ty::Ty::Lends(_)
            | ty::Ty::Clo(_)
            | ty::Ty::Param(_)
            | ty::Ty::Field(..)
            | ty::Ty::Dom(_)
            | ty::Ty::Var(_)
            | ty::Ty::Error => None,
        }
    }

    /// The domain it is a position of, by name.
    pub fn domain(&self) -> Option<&'s str> {
        let ty::Ty::Dom(d) = self.shown() else {
            return None;
        };
        (self.front.domains.get(d)).map(|d| d.name.as_str())
    }

    /// The struct or enum it is an instance of.
    pub fn decl(&self) -> Option<Item> {
        use cpl_next_decls::views::Items;
        let ty::Ty::Struct(id, ..) = self.shown() else {
            return None;
        };
        let s = Items::s(&*self.front.d, *id);
        Some(item_of(self.front, &item_start(&s.item), false))
    }

    /// Whether it implements the trait the program's scope names `name`, as the checker's
    /// impl lookup answers (the Signatures view).
    pub fn implements(&self, name: &str) -> bool {
        use cpl_next_decls::views::Names;
        let d = &*self.front.d;
        let named = d.syms.get(name).and_then(|s| Names::named(d, d.program, s));
        let Some(decls::Named::Trait(tr)) = named else {
            return false;
        };
        decls::Impls::of(d).has_impl(self.shown(), tr)
    }

    /// What a `.` after a value of this type can name: its fields, its own fns, and the fns of
    /// each impl the checker's lookup finds for it, by name.
    pub fn members(&self) -> Vec<(String, Item)> {
        use cpl_next_decls::views::Items;
        let (f, ty) = (self.front, self.shown());
        let mut out = Vec::new();
        let fn_item = |id| item_of(f, &Items::f(&*f.d, id).span, true);
        if let ty::Ty::Struct(id, ..) = ty {
            let s = Items::s(&*f.d, *id);
            for ((name, _), at) in s.fields.iter().zip(&s.field_at) {
                out.push((f.d.text(*name).to_string(), item_of(f, at, false)));
            }
            out.extend(
                s.methods
                    .iter()
                    .map(|(name, id)| (f.d.text(*name).to_string(), fn_item(*id))),
            );
        }
        for im in f.d.impls.iter() {
            if !im.replaced
                && decls::Impls::of(&*f.d).impl_args(im, ty).is_some()
                && decls::Impls::of(&*f.d).has_impl(ty, im.trait_.tr)
            {
                out.extend(
                    im.methods
                        .iter()
                        .map(|(name, id)| (f.d.text(*name).to_string(), fn_item(*id))),
                );
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out.dedup_by(|a, b| a.0 == b.0);
        out
    }

    /// That declaration's type arguments.
    pub fn args(&self) -> Vec<Type<'s>> {
        let ty::Ty::Struct(_, args, _) = self.shown() else {
            return Vec::new();
        };
        (args.iter()).map(|ty| Type { ty, ..*self }).collect()
    }
}

/// One unit of the program (contract 3): a fn it declares, or one of its top-level statements.
#[derive(Debug)]
pub struct Unit {
    /// The fn's name; `None` for a statement.
    pub name: Option<String>,
    /// Where it is in the program's text.
    pub span: cpl_diag::Span,
    /// The diagnostics placed in it.
    pub diags: Vec<Diag>,
    /// How many of its expressions the checker could not type (error nodes).
    pub untyped: usize,
    /// Whether lowering made its code: a fn's own function, a statement's part of `main`.
    pub lowered: bool,
}
