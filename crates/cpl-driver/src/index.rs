//! A program file's name index (editor/resolution.md §5): each name token its items and bodies
//! resolved, at its place in the file, with the declaration it names. Neither owner is redone
//! here: item names are `names(item)`'s, body names each checked body's.
use crate::check::{Local, Resolution, TypedFn};
use crate::front::items::{ItemAt, ItemNames, ItemOf, Items};
use crate::linked::{Body, Declared, Scope};
use cpl_base::build::Build;
use cpl_base::ids::{DeclKey, FileId, ItemId, ItemNo, ItemPath, Span, PROGRAM};
use cpl_db::db::{Db, DbError};
use cpl_items::decls::{self, Decls};
use cpl_syntax::ast::{self, AstNode};
use cpl_syntax::SyntaxNode;
use cpl_ty::ty::{self, VarRef};
use std::collections::HashMap;

/// A name token in its file and the declaration it names: `None` for a token that resolved to
/// nothing, or to what has no key yet (a const).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Indexed {
    pub at: Span,
    pub decl: Option<DeclKey>,
    /// It is the declaration's own name, not a use of it.
    pub declares: bool,
}

/// Each name token of program `root`'s own file under `build`, sorted by place.
pub(crate) fn index(db: &Db, root: &FileId, build: &Build) -> Result<Vec<Indexed>, DbError> {
    let mut out = Vec::new();
    let mut statements = HashMap::new();
    let mut seen: HashMap<String, u32> = HashMap::new();
    for item in db.get::<Items>(&(root.clone(), PROGRAM.into()))? {
        let Some(start) = db.get::<ItemAt>(&item)? else {
            continue;
        };
        let it = db.get::<ItemOf>(&item)?;
        let stmt = it.and_then(|i| ast::Item::cast(SyntaxNode::new_root(i.green))?.stmt());
        if let Some(stmt) = stmt.filter(|_| item.name.is_empty()) {
            let key = statement_key(&stmt);
            let nth = seen.entry(key.clone()).or_default();
            statements.insert(item.clone(), ItemPath::statement(PROGRAM, &key, *nth));
            *nth += 1;
        }
        out.extend(db.get::<ItemNames>(&item)?.iter().map(|n| Indexed {
            at: shifted(n.at, start),
            decl: Some(n.decl.clone()),
            declares: true,
        }));
    }
    let top = db.get::<crate::linked::Top>(&(root.clone(), build.clone()))?;
    let top = Top::new(&top.0.typed, statements);
    let d = db.get::<Declared>(root)?.0;
    let program = (d.module_names.iter())
        .position(|m| m == PROGRAM)
        .map(decls::ModId);
    let scope = Scope::Program(root.clone());
    let fns = (d.fns.ids()).filter(|&f| Some(d.f(f).module) == program);
    for f in fns.filter(|&f| crate::answered_alone(&*d, f)) {
        if let Some(a) = db.get::<Body>(&(scope.clone(), build.clone(), true, f))? {
            body(db, &Keys::new(&d, Some(f), &a.0.typed, &top), &mut out)?;
        }
    }
    body(db, &Keys::new(&d, None, top.typed, &top), &mut out)?;
    out.sort_by_key(|n| (n.at.start, n.at.end, !n.declares));
    out.dedup();
    Ok(out)
}

/// Each name token of the checked body `keys` reads, in the program's file.
fn body(db: &Db, keys: &Keys, out: &mut Vec<Indexed>) -> Result<(), DbError> {
    for r in keys
        .typed
        .resolved
        .iter()
        .filter(|r| &*r.item.module == PROGRAM)
    {
        let Some(start) = db.get::<ItemAt>(&r.item)? else {
            continue;
        };
        out.push(Indexed {
            at: shifted(r.at, start),
            decl: keys.of(&r.to),
            declares: matches!(r.to, Resolution::Binds(_)),
        });
    }
    Ok(())
}

/// What turns a body's resolutions, whose ids are this revision's, into declaration keys
/// (editor/resolution.md §2a): the one place that does.
struct Keys<'a> {
    d: &'a Decls,
    /// The fn whose body it is; `None` for the top level.
    owner: Option<ty::FnId>,
    typed: &'a TypedFn,
    /// Where each local's binder starts in the body's item.
    binders: HashMap<ty::LocalId, u32>,
    top: &'a Top<'a>,
}

impl<'a> Keys<'a> {
    fn new(
        d: &'a Decls,
        owner: Option<ty::FnId>,
        typed: &'a TypedFn,
        top: &'a Top<'a>,
    ) -> Keys<'a> {
        let binders = (typed.resolved.iter())
            .filter_map(|r| {
                let Resolution::Binds(VarRef::Local(l)) = r.to else {
                    return None;
                };
                Some((l, r.at.start))
            })
            .collect();
        Keys {
            d,
            owner,
            typed,
            binders,
            top,
        }
    }

    fn of(&self, to: &Resolution) -> Option<DeclKey> {
        use Resolution as R;
        let d = self.d;
        match to {
            R::Binds(v) | R::Var(v) => self.var(v),
            R::Fn { fn_, .. } | R::Method { fn_, .. } => Some(DeclKey::Item(fn_path(d, *fn_))),
            R::Field { struct_, index } => {
                let s = d.s(*struct_);
                Some(DeclKey::Field {
                    owner: item_path(&s.item),
                    name: d.text(s.fields.get(*index)?.0).to_string(),
                })
            }
            R::Variant { enum_, index } => {
                let e = d.s(*enum_);
                Some(DeclKey::Variant {
                    owner: item_path(&e.item),
                    name: d.text(e.variants.get(*index)?.0).to_string(),
                })
            }
            R::Const(_) | R::TypeValue { .. } | R::Error { .. } => None,
        }
    }

    /// A variable: a fn's parameter or local, a top-level value, or a local of a top-level
    /// statement. `self` and a library const have no key.
    fn var(&self, v: &VarRef) -> Option<DeclKey> {
        match v {
            VarRef::Local(l) => self.local(*l),
            VarRef::Global(g) => self.top.global(*g),
            VarRef::Named(ty::Named::Top(t)) => {
                let g = self.top.locals.iter().position(|l| l.binds == Some(*t))?;
                self.top.global(g)
            }
            VarRef::Named(ty::Named::Const(_)) => None,
        }
    }

    fn local(&self, l: ty::LocalId) -> Option<DeclKey> {
        let path = fn_path(self.d, self.owner?);
        let name = self.typed.locals.get(l)?.name.clone();
        if self.typed.params.contains(&l) {
            return Some(DeclKey::Param { fn_: path, name });
        }
        Some(DeclKey::Local {
            item: path,
            name,
            binder: *self.binders.get(&l)?,
        })
    }
}

/// What the top level's check says of its variables, which every body's names read.
struct Top<'a> {
    typed: &'a TypedFn,
    locals: &'a [Local],
    /// Where each global's binder is: its statement and its offset there.
    binders: HashMap<usize, (ItemId, u32)>,
    statements: HashMap<ItemId, ItemPath>,
}

impl<'a> Top<'a> {
    fn new(typed: &'a TypedFn, statements: HashMap<ItemId, ItemPath>) -> Top<'a> {
        let mut binders = HashMap::new();
        for r in &typed.resolved {
            if let Resolution::Binds(VarRef::Global(g)) = r.to {
                binders.entry(g).or_insert((r.item.clone(), r.at.start));
            }
        }
        Top {
            typed,
            locals: &typed.locals,
            binders,
            statements,
        }
    }

    /// Global `g`: a top-level value, or a local inside a top-level statement.
    fn global(&self, g: usize) -> Option<DeclKey> {
        let local = self.locals.get(g)?;
        let (item, binder) = self.binders.get(&g)?;
        let item = self.statements.get(item)?.clone();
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

/// A top-level statement's key: the name its `let` binds first, else a hash of its text.
fn statement_key(stmt: &ast::Stmt) -> String {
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

/// Fn `f`'s path: a method's is its item's, then its own name (`names(item)`'s too).
fn fn_path(d: &Decls, f: ty::FnId) -> ItemPath {
    let f = d.f(f);
    let name = match f.owner {
        Some(_) => format!("{}.{}", f.item.name, f.name),
        None => f.item.name.to_string(),
    };
    ItemPath::new(&f.item.module, &name, Some(f.params.len() as u32))
}

fn item_path(id: &ItemId) -> ItemPath {
    ItemPath::new(&id.module, &id.name, None)
}

fn shifted(at: Span, start: u32) -> Span {
    Span::new(start + at.start, start + at.end)
}
