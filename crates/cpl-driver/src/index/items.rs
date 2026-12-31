//! The program's items as their own text declares them, before any check.
use super::*;

/// Each program item's own declared names into `out`, its span into `scopes`, the names its
/// assignments write into `written`; and each top-level statement's path.
pub(super) fn item_names(
    db: &Db,
    root: &FileId,
    (out, scopes, written): (&mut Vec<Indexed>, &mut Vec<Span>, &mut Vec<Span>),
) -> Result<BTreeMap<ItemId, ItemPath>, DbError> {
    let mut statements = BTreeMap::new();
    let mut seen: BTreeMap<String, u32> = BTreeMap::new();
    for item in db.get::<Items>(&(root.clone(), PROGRAM.into()))? {
        let Some(start) = db.get::<ItemAt>(&item)? else {
            continue;
        };
        let syntax = db
            .get::<ItemOf>(&item)?
            .map(|i| SyntaxNode::new_root(i.green));
        // A fn's params are seen in the whole fn.
        scopes.extend((syntax.iter()).map(|s| shifted(s.span(), start)));
        written.extend(assigned(syntax.as_ref(), start));
        let stmt = syntax.and_then(ast::Item::cast).and_then(|i| i.stmt());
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
            member: false,
            seen_from: start + n.at.end,
            written: false,
            shown: None,
            offered: None,
            overloads: None,
            item_kind: None,
            std: false,
            site: None,
            binding: None,
        }));
    }
    Ok(statements)
}

/// The program's `@memo(word)` fns, which its top level checks as statements, each by the path
/// its item declares.
pub(super) fn memo_fns(
    db: &Db,
    d: &Decls,
    consts: &BTreeSet<ItemId>,
) -> Result<BTreeMap<ItemId, ItemPath>, DbError> {
    let mut out = BTreeMap::new();
    let named = (d.statements.iter()).filter(|i| !i.name.is_empty() && !consts.contains(*i));
    for item in named {
        let names = db.get::<ItemNames>(item)?;
        if let Some(DeclKey::Item(path)) = names.first().map(|n| &n.decl) {
            // A top-level domain is a named statement too. Only functions have arity.
            if path.arity.is_some() {
                out.insert(item.clone(), path.clone());
            }
        }
    }
    Ok(out)
}

/// Each name the assignments of item `syntax`, at `start`, write.
fn assigned(syntax: Option<&SyntaxNode>, start: u32) -> impl Iterator<Item = Span> + '_ {
    (syntax.into_iter().flat_map(|s| s.descendants()))
        .filter_map(ast::AssignStmt::cast)
        .filter_map(|a| a.target())
        .filter_map(written_name)
        .map(move |t| shifted(t.span(), start))
}

/// Each contextual word the program's items read as a keyword, in order.
pub(super) fn keywords(db: &Db, root: &FileId) -> Result<Vec<Span>, DbError> {
    let mut out = Vec::new();
    for item in db.get::<Items>(&(root.clone(), PROGRAM.into()))? {
        let (Some(start), Some(syntax)) = (db.get::<ItemAt>(&item)?, db.get::<ItemOf>(&item)?)
        else {
            continue;
        };
        let words = SyntaxNode::new_root(syntax.green).tokens();
        let words = words.filter(|t| t.kind() == TokenKind::Word);
        out.extend(words.map(|t| shifted(t.span(), start)));
    }
    out.sort_by_key(|s| s.start);
    Ok(out)
}

/// Whether module `m` is the program's file: the program or an inline `mod` in it (R11.1.3).
pub(super) fn in_program(d: &Decls, program: Option<decls::ModId>, m: decls::ModId) -> bool {
    program.is_some() && d.of_program(m)
}

/// Whether `name`, declared in module `m`, is the whole item `item` names, not a member of it:
/// an inline `mod`'s item is named under the mod's path, as `geo.BASE` (R11.1.3).
pub(super) fn named_by_item(d: &Decls, m: decls::ModId, item: &ItemId, name: &str) -> bool {
    let inline = d.within.get(m.0).copied().flatten().is_some();
    *item.name == *name || (inline && item.name.ends_with(&format!(".{name}")))
}

/// Const `c`'s path: a struct's const is named in its struct, as `Dir4.up`, the way its methods
/// are; either is named under its item's path.
pub(super) fn const_path(d: &Decls, c: &decls::LibConst) -> ItemPath {
    let item: &str = &c.item.name;
    let path = match (
        named_by_item(d, c.module, &c.item, &c.name),
        c.name.rsplit_once('.'),
    ) {
        (true, _) | (false, None) => item.to_string(),
        (false, Some((_, last))) => format!("{item}.{last}"),
    };
    ItemPath::new(&c.item.module, &path, None)
}

/// `out` sorted by place, one name per declaration at each: a program `const`'s is twice, its
/// item's name and the binder the checker records.
pub(super) fn merge(out: &mut Vec<Indexed>) {
    out.sort_by_key(|n| (n.at.start, n.at.end, !n.declares));
    out.dedup_by(|later, kept| {
        let same = (later.at, &later.decl, later.declares) == (kept.at, &kept.decl, kept.declares);
        if same {
            kept.binding = kept.binding.or(later.binding);
            kept.shown = kept.shown.take().or_else(|| later.shown.take());
        }
        same
    });
}

/// Core type `c`, by its name in the docs' `builtin` module.
pub(super) fn core_path(c: decls::CoreType) -> ItemPath {
    ItemPath::new(crate::docs::BUILTIN_MODULE, core_name(c), None)
}

pub(crate) fn core_name(c: decls::CoreType) -> &'static str {
    match c {
        decls::CoreType::Prim(p) => p.name(),
        decls::CoreType::Raw => cpl_ty::prim::RAW,
    }
}

pub(super) fn item_path(id: &ItemId) -> ItemPath {
    ItemPath::new(&id.module, &id.name, None)
}
