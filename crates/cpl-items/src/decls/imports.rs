//! What a `use` line names: the module it imports from and the names it imports (R11.2.1).
use super::*;
use cpl_syntax::ast;
use forms::UseForm;

/// The module `s` imports from, by index and name, and the names it imports by name.
pub(super) fn imported_from<'u>(
    sc: &Scopes,
    s: &'u UseForm,
) -> Option<(usize, String, &'u [String])> {
    let index = |m: &str| sc.names.iter().position(|n| n == m);
    let module = s.path.join(".");
    // `use std.rand.Rng` names one item of `std.rand`.
    let one = s.names.is_empty() && !s.glob && index(&module).is_none();
    let (module, ns) = match s.path.split_last().filter(|_| one) {
        Some((last, init)) => (init.join("."), std::slice::from_ref(last)),
        None => (module, &s.names[..]),
    };
    Some((index(&module)?, module, ns))
}

/// What each word of use line `u` names, item-relative: each module its path names, then each
/// item it imports by name.
pub(super) fn use_names(sc: &Scopes, u: &ast::UseDecl) -> UseNames {
    let s = UseForm::read(false, u);
    let path: Vec<_> = u.path().collect();
    let modules = (1..=path.len()).filter_map(|k| {
        let t = sc.names.iter().position(|n| *n == s.path[..k].join("."))?;
        Some((path[k - 1].span(), Named::Module(ModId(t))))
    });
    let mut out: Vec<_> = modules.collect();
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
        .filter_map(|(n, w)| Some((w.span(), exported(sc, t, n)?)));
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
