//! The program's top level as the index keys it: its statements and the globals they bind.
use super::*;

/// What the top level's check says of its variables, which every body's names read.
pub(super) struct Top<'a> {
    pub(super) typed: &'a TypedFn,
    pub(super) locals: &'a [Local],
    /// Where each global's binder is: its statement and its offset there.
    binders: BTreeMap<usize, (ItemId, u32)>,
    statements: BTreeMap<ItemId, ItemPath>,
    /// The program's `const` items, whose values the top level checks too.
    consts: BTreeSet<ItemId>,
    /// The program's `@memo(word)` fns, the top level's statements too, by the path each declares.
    memos: BTreeMap<ItemId, ItemPath>,
}

impl<'a> Top<'a> {
    pub(super) fn new(
        typed: &'a TypedFn,
        statements: BTreeMap<ItemId, ItemPath>,
        (consts, memos): (BTreeSet<ItemId>, BTreeMap<ItemId, ItemPath>),
        places: &Places,
    ) -> Top<'a> {
        let mut binders = BTreeMap::new();
        for (r, to) in
            (typed.resolved.iter()).flat_map(|r| r.to.answers().iter().map(move |to| (r, to)))
        {
            if let Resolution::Binds(VarRef::Global(g)) = *to {
                if let Some(at) = places.local(&r.at) {
                    binders.entry(g).or_insert((r.at.item.clone(), at.start));
                }
            }
        }
        Top {
            typed,
            locals: &typed.locals,
            binders,
            statements,
            consts,
            memos,
        }
    }

    /// The path of the top level's item `item`: a statement's, or a program `@memo` fn's, which
    /// the top level checks as a statement.
    pub(super) fn statement(&self, item: &ItemId) -> ItemPath {
        (self.statements.get(item).cloned()).unwrap_or_else(|| item_path(item))
    }

    /// Where global `g` is declared when it is a program `@memo` fn: the fn's name.
    pub(super) fn memo_at(&self, g: usize) -> Option<SourceId> {
        let (item, at) = self.binders.get(&g)?;
        let top = self.locals.get(g)?.top;
        (top && self.memos.contains_key(item)).then(|| item.at(Span::new(*at, *at)))
    }

    /// The `const` item that binds global `g`.
    pub(super) fn const_item(&self, g: usize) -> Option<&ItemId> {
        let (item, _) = self.binders.get(&g)?;
        self.consts.contains(item).then_some(item)
    }

    /// Global `g`: a top-level value, or a local inside a top-level statement.
    pub(super) fn global(&self, g: usize) -> Option<DeclKey> {
        let local = self.locals.get(g)?;
        let (item, binder) = self.binders.get(&g)?;
        if self.consts.contains(item) {
            return Some(DeclKey::Item(item_path(item)));
        }
        if let Some(path) = self.memos.get(item).filter(|_| local.top) {
            return Some(DeclKey::Item(path.clone()));
        }
        let item = self.statement(item);
        let name = local.name.clone();
        Some(match local.top {
            true => DeclKey::TopValue { item, name },
            false => DeclKey::Local {
                item,
                name,
                binder: *binder,
            },
        })
    }
}

/// The variable assignment target `e` writes: the name at its root, through fields and
/// indices.
pub(super) fn written_name(mut e: ast::Expr) -> Option<cpl_syntax::SyntaxToken> {
    loop {
        if let ast::Expr::Name(n) = &e {
            return n.ident();
        }
        e = if let ast::Expr::Field(f) = &e {
            f.base()?
        } else if let ast::Expr::Index(i) = &e {
            i.base()?
        } else {
            return None;
        };
    }
}

/// A top-level statement's key: the name its `let` binds first, else a hash of its text.
pub(super) fn statement_key(stmt: &ast::Stmt) -> String {
    let named = || {
        let ast::Stmt::Let(l) = stmt else {
            return None;
        };
        let Some(ast::Pattern::Path(p)) = l.patterns().next() else {
            return None;
        };
        p.binding()
    };
    if let Some(t) = named() {
        return format!("let {}", t.text());
    }
    let text = stmt.syntax().text().to_string();
    format!("#{:016x}", ItemNo::of_key(0, &text).0)
}
