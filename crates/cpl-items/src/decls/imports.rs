//! What a `use` line names: the module it imports from and the names it imports (R11.2.1).
use super::*;
use cpl_syntax::ast;
use forms::UseForm;

/// What each word of a `use` line names, item-relative.
pub type UseNames = Vec<(Span, UseWord)>;

/// What a word of a `use` line names.
#[derive(Clone, PartialEq, Debug)]
pub enum UseWord {
    /// The library root the path starts at, by name: `std` of `use std.marks` (R11.2.1).
    Root(String),
    /// A module the path names, or an item the line imports.
    Named(Named),
}

/// The module `s` imports from, by index and name, and the names it imports by name.
pub(super) fn imported_from<'u>(
    sc: &Scopes,
    s: &'u UseForm,
) -> Option<(usize, String, &'u [String])> {
    let index = |m: &str| sc.names.iter().position(|n| n == m);
    if s.cut {
        return None;
    }
    let module = s.path.join(".");
    // `use std.rand.Rng` names one item of `std.rand`; a path of one word names no item.
    let one = s.names.is_empty() && !s.glob && s.path.len() > 1 && index(&module).is_none();
    let (module, ns) = match s.path.split_last().filter(|_| one) {
        Some((last, init)) => (init.join("."), std::slice::from_ref(last)),
        None => (module, &s.names[..]),
    };
    Some((index(&module)?, module, ns))
}

/// What each word of use line `u` names, item-relative: the library root its path starts at,
/// each module its path names, then each item it imports by name.
pub(super) fn use_names(sc: &Scopes, u: &ast::UseDecl) -> UseNames {
    let s = UseForm::read(false, u);
    let path: Vec<_> = u.path().collect();
    let module = |k: usize| {
        let name = s.path.get(..k)?.join(".");
        sc.names.iter().position(|n| *n == name)
    };
    // A library module is named from its root (`std.marks`, `lib.flow`), so a first word that
    // is no module but starts one the build loaded is that module's root, however much of the
    // path follows it: `use std.` cut short still starts at `std`.
    let rooted = |w: &str| {
        sc.names
            .iter()
            .any(|n| n.strip_prefix(w).is_some_and(|r| r.starts_with('.')))
    };
    let root = (path.first().zip(s.path.first()))
        .filter(|(_, w)| module(1).is_none() && rooted(w))
        .map(|(t, w)| (t.span(), UseWord::Root(w.clone())));
    let modules = (1..=path.len()).filter_map(|k| {
        Some((
            path[k - 1].span(),
            UseWord::Named(Named::Module(ModId(module(k)?))),
        ))
    });
    let mut out: Vec<_> = root.into_iter().chain(modules).collect();
    let Some((t, _, ns)) = imported_from(sc, &s) else {
        return out;
    };
    let words: Vec<_> = match s.names.is_empty() {
        true => path.last().into_iter().cloned().collect(),
        false => (u.names().iter())
            .flat_map(|n| n.names().collect::<Vec<_>>())
            .collect(),
    };
    let named = ns
        .iter()
        .zip(words)
        .filter_map(|(n, w)| Some((w.span(), UseWord::Named(exported(sc, t, n)?))));
    out.extend(named);
    out
}

/// Records what each word of each `use` line of the modules in `built` names.
pub(super) fn record_uses(d: &mut Decls, sc: &Scopes, built: &[crate::modules::Module]) {
    for m in built {
        let Some(mi) = sc.names.iter().position(|n| *n == m.name) else {
            continue;
        };
        for it in m.items.iter() {
            if let Some(ast::Decl::Use(u)) = it.item.decl() {
                d.use_names
                    .push((ModId(mi), it.id.clone(), use_names(sc, &u)));
            }
        }
    }
}
