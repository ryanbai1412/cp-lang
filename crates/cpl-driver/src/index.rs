//! A program file's name index (editor/resolution.md §5): each name token its items and bodies
//! resolved, at its place in the file, with the declaration it names. Neither owner is redone
//! here: item names are `names(item)`'s, body names each checked body's.
use crate::check::{Resolution, TypedFn};
use crate::front::items::{ItemAt, ItemNames, Items};
use crate::linked::{Body, Declared, Scope};
use cpl_base::build::Build;
use cpl_base::ids::{DeclKey, FileId, ItemId, ItemPath, Span, PROGRAM};
use cpl_db::db::{Db, DbError};
use cpl_items::decls::{self, Decls};
use cpl_ty::ty::{self, VarRef};
use std::collections::HashMap;

/// A name token in its file and the declaration it names: `None` for a token that resolved to
/// nothing, or to what has no key yet (a top-level value, a const, a top-level run's local).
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
    for item in db.get::<Items>(&(root.clone(), PROGRAM.into()))? {
        let Some(start) = db.get::<ItemAt>(&item)? else {
            continue;
        };
        out.extend(db.get::<ItemNames>(&item)?.iter().map(|n| Indexed {
            at: shifted(n.at, start),
            decl: Some(n.decl.clone()),
            declares: true,
        }));
    }
    let d = db.get::<Declared>(root)?.0;
    let program = (d.module_names.iter())
        .position(|m| m == PROGRAM)
        .map(decls::ModId);
    let scope = Scope::Program(root.clone());
    let fns = (d.fns.ids()).filter(|&f| Some(d.f(f).module) == program);
    for f in fns.filter(|&f| crate::answered_alone(&*d, f)) {
        if let Some(a) = db.get::<Body>(&(scope.clone(), build.clone(), true, f))? {
            body(db, &Keys::new(&d, Some(f), &a.0.typed), &mut out)?;
        }
    }
    let top = db.get::<crate::linked::Top>(&(root.clone(), build.clone()))?;
    body(db, &Keys::new(&d, None, &top.0.typed), &mut out)?;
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
}

impl<'a> Keys<'a> {
    fn new(d: &'a Decls, owner: Option<ty::FnId>, typed: &'a TypedFn) -> Keys<'a> {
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

    /// A fn's parameter or local; a top-level value, `self` and a top-level run's local have
    /// no key yet.
    fn var(&self, v: &VarRef) -> Option<DeclKey> {
        let (VarRef::Local(l), Some(f)) = (v, self.owner) else {
            return None;
        };
        let path = fn_path(self.d, f);
        let name = self.typed.locals.get(*l)?.name.clone();
        if self.typed.params.contains(l) {
            return Some(DeclKey::Param { fn_: path, name });
        }
        Some(DeclKey::Local {
            item: path,
            name,
            binder: *self.binders.get(l)?,
        })
    }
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
