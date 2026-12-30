//! The types an item's signature or header writes, as uses of what they name.
use super::*;

/// The struct names each program fn's signature writes, as uses of the struct.
pub(super) fn signature_types(
    db: &Db,
    d: &Decls,
    program: Option<decls::ModId>,
    keys: &Keys,
    out: &mut Vec<Indexed>,
) -> Result<(), DbError> {
    let program_fns = (d.fns.ids()).filter(|&f| in_program(d, program, d.f(f).module));
    for f in program_fns {
        let fd = d.f(f);
        if let Some(spans) = db.get::<ItemSpans>(&fd.item)? {
            type_uses(keys, &spans, &fd.type_names, &|p| generic_key(d, f, p), out);
        }
    }
    let program_structs = (d.structs.ids()).filter(|&s| in_program(d, program, d.s(s).module));
    for sd in program_structs.map(|s| d.s(s)) {
        if let Some(spans) = db.get::<ItemSpans>(&sd.item)? {
            let generic = |p: usize| Some(generic_of(&sd.item, sd.generics.get(p)?));
            type_uses(keys, &spans, &sd.type_names, &generic, out);
        }
    }
    for (_, item, names) in d
        .use_names
        .iter()
        .filter(|(m, ..)| in_program(d, program, *m))
    {
        if let Some(start) = db.get::<ItemAt>(item)? {
            for (at, word) in names {
                let key = match word {
                    decls::UseWord::Root(r) => DeclKey::Root(r.as_str().into()),
                    decls::UseWord::Named(decls::Named::Module(m)) => {
                        DeclKey::Module(d.module_names[m.0].as_str().into())
                    }
                    decls::UseWord::Named(n) => {
                        if let Some(to) = imported(*n) {
                            out.push(used(shifted(*at, start), keys.of(&to), keys.shown(&to)));
                        }
                        continue;
                    }
                };
                let shown = keys.shows.of_key(&key);
                out.push(used(shifted(*at, start), Some(key), shown));
            }
        }
    }
    let decorated = (d.decorator_names.iter()).filter(|(m, ..)| in_program(d, program, *m));
    for (_, item, names) in decorated {
        if let Some(start) = db.get::<ItemAt>(item)? {
            for (at, word) in names {
                let (decl, shown) = match word {
                    decls::DecoratorWord::Decorator(x) => {
                        let key = DeclKey::Decorator(x.name().into());
                        let shown = keys.shows.of_key(&key);
                        (Some(key), shown)
                    }
                    decls::DecoratorWord::Table(s) => {
                        let to = Resolution::written(decls::TypeName::Struct(*s));
                        (keys.of(&to), keys.shown(&to))
                    }
                };
                out.push(used(shifted(*at, start), decl, shown));
            }
        }
    }
    let program_items = (d.item_type_names.iter()).filter(|(m, ..)| in_program(d, program, *m));
    for (_, item, names) in program_items {
        if let Some(spans) = db.get::<ItemSpans>(item)? {
            let generics = item_generics(d, item);
            let generic = |p: usize| Some(generic_of(item, generics.get(p)?));
            type_uses(keys, &spans, names, &generic, out);
        }
    }
    Ok(())
}

/// The types `names`, by node id in an item whose ids lie at `spans`, name, as uses of their
/// declarations. `generic` keys the item's type parameters by position.
pub(super) fn type_uses(
    keys: &Keys,
    spans: &[Span],
    names: &[(NodeId, decls::TypeName)],
    generic: &dyn Fn(usize) -> Option<DeclKey>,
    out: &mut Vec<Indexed>,
) {
    for (at, name) in names {
        let (decl, shown) = if let decls::TypeName::Generic(p) = name {
            let decl = generic(*p);
            let shown = decl.as_ref().and_then(|k| keys.shows.of_key(k));
            (decl, shown)
        } else {
            let to = Resolution::written(name.clone());
            (keys.of(&to), keys.shown(&to))
        };
        if let Some(at) = spans.get(at.0 as usize) {
            out.push(used(*at, decl, shown));
        }
    }
}

/// Type parameter `p` of fn `f`: its owner's, or its own.
pub(super) fn generic_key(d: &Decls, f: ty::FnId, p: usize) -> Option<DeclKey> {
    let fd = d.f(f);
    let name = d.text(*fd.generics.get(p)?);
    let item = match p < fd.owner_generics {
        true => item_path(&fd.item),
        false => fn_path(d, f),
    };
    Some(DeclKey::Generic {
        item,
        name: name.to_string(),
    })
}

/// Type parameter `name` of the struct, impl or alias `item`.
pub(super) fn generic_of(item: &ItemId, name: &str) -> DeclKey {
    DeclKey::Generic {
        item: item_path(item),
        name: name.to_string(),
    }
}

/// The type parameters impl or alias `item` writes, in order.
pub(super) fn item_generics(d: &Decls, item: &ItemId) -> Vec<String> {
    if let Some(i) = d.impls.iter().find(|i| i.at.item == *item) {
        return i.generics.clone();
    }
    let alias = d.aliases.iter().find(|a| a.at.item == *item);
    let names = alias.iter().flat_map(|a| a.generics.iter());
    names.map(|g| d.text(*g).to_string()).collect()
}

/// A use, at `at` of an item at `start`, of `decl`.
/// A use written at `at` in the file.
fn used(at: Span, decl: Option<DeclKey>, shown: Option<Arc<Shown>>) -> Indexed {
    Indexed {
        at,
        decl,
        declares: false,
        member: false,
        seen_from: at.end,
        written: false,
        shown,
        offered: None,
        overloads: None,
        item_kind: None,
        std: false,
        site: None,
        binding: None,
    }
}

/// What a `use` line names, as what a written use of it resolves to.
fn imported(n: decls::Named) -> Option<Resolution> {
    use decls::Named as N;
    Some(match n {
        N::Fn(fn_) => Resolution::Fn {
            fn_,
            targs: Vec::new(),
        },
        N::Struct(s) => Resolution::Type(TypeRef::Struct(s)),
        N::Alias(a) => Resolution::Type(TypeRef::Alias(a)),
        N::Const(c) => Resolution::Const(c),
        N::Trait(_) | N::Refused(_) | N::Context(_) | N::Module(_) => return None,
    })
}
