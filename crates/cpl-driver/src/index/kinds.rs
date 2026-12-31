//! What each indexed name names: an item's kind, whether std declares it and where.
use super::{const_path, fn_path, item_path, Binding, Indexed, OfferKind};
use crate::front::items::ItemNames;
use cpl_base::ids::{DeclKey, FileId, ItemId, ItemPath, Span};
use cpl_db::db::{Db, DbError};
use cpl_items::decls::{self, Decls};
use cpl_items::modules::Loaded;
use cpl_ty::ty::Ty;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Each name's `written`, from the assignment targets `written`; its `item_kind`, `std` and
/// `site`, from what its key names; and the `binding` any name of its variable has.
pub(super) fn facts(
    db: &Db,
    (d, loaded): (&Decls, &Loaded),
    root: &FileId,
    (written, memos): (&[Span], &BTreeMap<ItemId, ItemPath>),
    out: &mut [Indexed],
) -> Result<(), DbError> {
    let mut kinds = items(d, &wanted(out));
    for (item, path) in memos {
        kinds.insert(path.clone(), (OfferKind::Fn, item.clone()));
    }
    let std_modules = db.get::<crate::front::StdIndexed>(&())?;
    for n in out.iter_mut() {
        n.written = !n.declares && written.contains(&n.at);
        let Some(key) = &n.decl else { continue };
        if let DeclKey::Item(path) = key {
            n.item_kind = kinds.get(path).map(|(kind, _)| *kind);
            if &*path.module == crate::docs::BUILTIN_MODULE {
                n.item_kind = Some(OfferKind::Prim);
            }
        }
        n.std = match home(key) {
            Home::Item(ItemPath { module, .. }) | Home::Module(module) => {
                &**module == crate::docs::BUILTIN_MODULE
                    || std_modules.names.iter().any(|m| m == &**module)
            }
            Home::Root(root) => root == cpl_items::modules::STD,
            Home::Language => true,
        };
    }
    let bound: BTreeMap<DeclKey, Binding> = (out.iter())
        .filter_map(|n| Some((n.decl.clone()?, n.binding?)))
        .collect();
    for n in out.iter_mut() {
        n.binding = n.decl.as_ref().and_then(|k| bound.get(k).copied());
    }
    sites(db, loaded, root, &kinds, out)
}

/// Each name's `site`: its declaration's name in `root` where the index holds it, else the name
/// `names` gives of the key in the item declaring it, in that item's file.
fn sites(
    db: &Db,
    loaded: &Loaded,
    root: &FileId,
    items: &BTreeMap<ItemPath, (OfferKind, ItemId)>,
    out: &mut [Indexed],
) -> Result<(), DbError> {
    let mut sites: BTreeMap<DeclKey, Option<(FileId, Span)>> = (out.iter())
        .filter(|n| n.declares)
        .filter_map(|n| Some((n.decl.clone()?, Some((root.clone(), n.at)))))
        .collect();
    for n in out.iter_mut() {
        let Some(key) = &n.decl else { continue };
        if !sites.contains_key(key) {
            let site = match (key, home(key)) {
                // An owned domain is where its owner binds it.
                (DeclKey::Owned { owner, .. }, _) => sites.get(&**owner).cloned().flatten(),
                (_, Home::Item(path)) => {
                    written_at(db, loaded, items.get(path).map(|(_, i)| i), key)?
                }
                (_, Home::Module(name)) => module_site(loaded, name),
                // A root and a decorator have no text of their own to open.
                (_, Home::Root(_) | Home::Language) => None,
            };
            sites.insert(key.clone(), site);
        }
        n.site = sites[key].clone();
    }
    Ok(())
}

/// Where `item` writes the name declaring `key`, in its file; `None` for an item not loaded.
fn written_at(
    db: &Db,
    loaded: &Loaded,
    item: Option<&ItemId>,
    key: &DeclKey,
) -> Result<Option<(FileId, Span)>, DbError> {
    let Some(item) = item.filter(|i| loaded.index.contains_key(&*i.module)) else {
        return Ok(None);
    };
    let names = db.get::<ItemNames>(item)?;
    Ok(names.iter().find(|n| &n.decl == key).map(|n| {
        let at = item.at(n.at);
        (item.file.clone(), loaded.text_of(&at).span(&at))
    }))
}

/// The `(module, item name)` of each item the keys of `out` may be in: a path's own name, and
/// for a member's `Item.name` its item's.
fn wanted(out: &[Indexed]) -> BTreeSet<(Arc<str>, Arc<str>)> {
    let paths = (out.iter()).filter_map(|n| match home(n.decl.as_ref()?) {
        Home::Item(path) => Some(path),
        Home::Module(_) | Home::Root(_) | Home::Language => None,
    });
    let mut wanted = BTreeSet::new();
    for p in paths {
        if let Some((item, _)) = p.name.rsplit_once('.') {
            wanted.insert((p.module.clone(), item.into()));
        }
        wanted.insert((p.module.clone(), p.name.clone()));
    }
    wanted
}

/// What each item a `DeclKey::Item` may name is, and which item it is, by its path; an enum
/// before the payload structs of its variants. Only fns of items in `wanted` are pathed: a
/// fn's path costs a walk of its item's members, and std has thousands.
fn items(
    d: &Decls,
    wanted: &BTreeSet<(Arc<str>, Arc<str>)>,
) -> BTreeMap<ItemPath, (OfferKind, ItemId)> {
    let named = |i: &ItemId| wanted.contains(&(i.module.clone(), i.name.clone()));
    let fns = d.fns.ids().filter(|&f| named(&d.f(f).item)).map(|f| {
        let kind = match d.f(f).owner {
            Some(_) => OfferKind::Method,
            None => OfferKind::Fn,
        };
        (fn_path(d, f), (kind, d.f(f).item.clone()))
    });
    let structs = d.structs.iter().map(|s| {
        let kind = match s.variants.is_empty() {
            true => OfferKind::Struct,
            false => OfferKind::Enum,
        };
        (item_path(&s.item), (kind, s.item.clone()))
    });
    let aliases =
        (d.aliases.iter()).map(|a| (item_path(&a.at.item), (OfferKind::Alias, a.at.item.clone())));
    let domains = (d.top_doms.values()).filter_map(|t| {
        let Ty::Dom(i) = t else { return None };
        Some((item_path(&i.item), (OfferKind::Domain, i.item.clone())))
    });
    let made =
        (d.top_types.iter()).map(|(_, item, t)| (item_path(item), (made_kind(d, t), item.clone())));
    let consts = (d.consts.iter()).map(|c| (const_path(d, c), (OfferKind::Const, c.item.clone())));
    let contexts =
        (d.contexts.iter()).map(|c| (item_path(&c.item), (OfferKind::Context, c.item.clone())));
    let mut kinds = BTreeMap::new();
    let all = fns
        .chain(contexts)
        .chain(aliases)
        .chain(domains)
        .chain(made)
        .chain(consts)
        .chain(structs);
    for (path, (kind, item)) in all {
        if kind == OfferKind::Enum {
            kinds.insert(path, (kind, item));
        } else {
            kinds.entry(path).or_insert((kind, item));
        }
    }
    kinds
}

/// Where a declaration is: in an item, a module itself, or a library root itself.
enum Home<'a> {
    Item(&'a ItemPath),
    Module(&'a Arc<str>),
    Root(&'a str),
    /// A decorator: the language's own, written in no file.
    Language,
}

/// Where module `name` starts: its file's first byte. `None` for an inline `mod name:`, whose
/// file starts its outer module, and for a module not loaded or with no items.
fn module_site(loaded: &Loaded, name: &str) -> Option<(FileId, Span)> {
    let m = loaded.modules.get(*loaded.index.get(name)?)?;
    let item = m.items.iter().next().filter(|_| m.within.is_none())?;
    Some((item.id.file.clone(), Span::new(0, 0)))
}

/// The item whose text declares what `key` names, or the module or root it names.
fn home(key: &DeclKey) -> Home<'_> {
    Home::Item(match key {
        DeclKey::Module(name) => return Home::Module(name),
        DeclKey::Root(name) => return Home::Root(name),
        DeclKey::Decorator(_) => return Home::Language,
        DeclKey::Owned { owner, .. } => return home(owner),
        DeclKey::Item(path) => path,
        DeclKey::TopValue { item, .. }
        | DeclKey::Local { item, .. }
        | DeclKey::Label { item, .. }
        | DeclKey::Domain { item, .. } => item,
        DeclKey::Param { fn_, .. } => fn_,
        DeclKey::Generic { item, .. } => item,
        DeclKey::Field { owner, .. } | DeclKey::Variant { owner, .. } => owner,
        DeclKey::CtxField { ctx, .. } => ctx,
    })
}

/// What a type made under a name is: a product domain's is a domain; `type Z = Mod(p)`'s a
/// struct a call builds.
pub(super) fn made_kind(d: &Decls, t: &Ty) -> OfferKind {
    let mut shapes = d.tuples.values().chain(d.records.values());
    match matches!(t, Ty::Struct(s, ..) if shapes.any(|p| p == s)) {
        true => OfferKind::Domain,
        false => OfferKind::Struct,
    }
}

/// How alias `a` is offered: as a struct when it names one, which a call of it builds (`Z(0)`
/// for `type Z = Mod<p>`, `Cell(1, 2)` for `type Cell = (Int, Int)`, R02.6.2); else as a type.
pub(super) fn alias(d: &Decls, a: &decls::AliasDecl) -> OfferKind {
    match builds(d, a, d.aliases.len()) {
        true => OfferKind::Struct,
        false => OfferKind::Alias,
    }
}

/// Whether a call of alias `a` builds a value: a struct's, through at most `depth` aliases it
/// names in turn, a tuple's or a record's.
fn builds(d: &Decls, a: &decls::AliasDecl, depth: usize) -> bool {
    use cpl_syntax::ast::Type;
    let Some(ty) = cpl_items::syntax_ref::cast(cpl_items::views::TypeTables::node(d, &a.ty)) else {
        return false;
    };
    match &ty {
        Type::Tuple(t) => !t.is_grouping() && !t.elems().is_empty(),
        Type::Record(_) => true,
        Type::Path(_) => alias_struct(d, a, depth).is_some(),
        Type::Alphabet(_)
        | Type::Array(_)
        | Type::DomainBinder(_)
        | Type::Fn(_)
        | Type::Infer(_)
        | Type::Literal(_)
        | Type::Optional(_)
        | Type::Range(_)
        | Type::TypeOf(_) => false,
    }
}

/// The struct alias `a` names, through at most `depth` aliases it names in turn: one defined by
/// itself is E0323 and names none.
pub(super) fn alias_struct(
    d: &Decls,
    a: &decls::AliasDecl,
    depth: usize,
) -> Option<cpl_ty::ty::StructId> {
    use decls::Named;
    let Some(cpl_syntax::ast::Type::Path(p)) =
        cpl_items::syntax_ref::cast(cpl_items::views::TypeTables::node(d, &a.ty))
    else {
        return None;
    };
    let mut segs = p.segments();
    let (Some(n), None) = (segs.next(), segs.next()) else {
        return None;
    };
    match a.names.get(&d.syms.get(n.text())?).copied()? {
        Named::Struct(s) => d.s(s).variants.is_empty().then_some(s),
        Named::Alias(b) => (depth > 0)
            .then(|| alias_struct(d, &d.aliases[b], depth - 1))
            .flatten(),
        Named::Fn(_)
        | Named::Trait(_)
        | Named::Refused(_)
        | Named::Const(_)
        | Named::Context(_)
        | Named::Module(_) => None,
    }
}
