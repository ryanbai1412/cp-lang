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

impl UseForm {
    /// A path ending in a module imports that module. A final item name
    /// instead means the same thing as a single name in braces (R11.2.1).
    pub(crate) fn imported_from(&self, modules: &[String]) -> Option<(usize, String, &[String])> {
        if self.cut {
            return None;
        }
        let index = |m: &str| modules.iter().position(|n| n == m);
        let module = self.path.join(".");
        if let Some(t) = index(&module) {
            return Some((t, module, &self.names));
        }
        if self.glob || !self.names.is_empty() || self.path.len() < 2 {
            return None;
        }
        let (last, init) = self.path.split_last()?;
        let module = init.join(".");
        Some((index(&module)?, module, std::slice::from_ref(last)))
    }
}

/// What each word of use line `u` names, item-relative: the library root its path starts at,
/// each module its path names, then each item it imports by name.
fn use_names(
    sc: &Scopes,
    u: &ast::UseDecl,
    mut check: impl FnMut(usize, &str, &str, Span, Option<Named>),
) -> UseNames {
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
    let Some((t, module, ns)) = s.imported_from(sc.names) else {
        return out;
    };
    let words: Vec<_> = match s.names.is_empty() {
        true => path.last().into_iter().cloned().collect(),
        false => (u.names().iter())
            .flat_map(|n| n.names().collect::<Vec<_>>())
            .collect(),
    };
    for (name, word) in ns.iter().zip(words) {
        let item = exported(sc, t, name);
        check(t, &module, name, word.span(), item);
        if let Some(x) = item {
            out.push((word.span(), UseWord::Named(x)));
        }
    }
    out
}

/// Records what each word of each `use` line of the modules in `built` names.
pub(super) fn record_uses(d: &mut Decls, sc: &Scopes, built: &[crate::modules::Module]) {
    for m in built {
        let Some(mi) = sc.names.iter().position(|n| *n == m.name) else {
            continue;
        };
        // A library slice can omit imports it does not reach. Only the
        // program and its inline modules have complete declarations.
        let program = d.of_program(ModId(mi));
        for it in m.items.iter() {
            let Some(ast::Decl::Use(u)) = it.item.decl() else {
                continue;
            };
            let names = use_names(sc, &u, |t, module, name, span, target| {
                if !program {
                    return;
                }
                let at = it.id.at(span);
                let msg = match target {
                    None if sc.modules[t].own.contains_key(name) => {
                        let rule = cpl_diag::msgs::check::PRIVATE_NAME;
                        let mut msg = Msg::verdict(rule.code(), rule.say(&[&name, &module]));
                        msg.help = Some(format!("mark `{name}` `pub` in `mod {module}`"));
                        Msg::at(at, msg)
                    }
                    None => {
                        let rule = cpl_diag::msgs::check::MODULE_HAS_NO_PUBLIC;
                        Msg::at(at, Msg::verdict(rule.code(), rule.say(&[&module, &name])))
                    }
                    Some(_) if sc.modules[mi].own.contains_key(name) => {
                        let rule = cpl_diag::msgs::check::IMPORTED_TWICE;
                        let mut msg = Msg::verdict(rule.code(), rule.say(&[&name]));
                        // Look up the local token only on a collision (R11.2.3).
                        let local = m.items.iter().find_map(|x| {
                            let token = x.item.name()?;
                            (token.text() == name
                                && !matches!(x.item.decl(), Some(ast::Decl::Use(_))))
                            .then(|| x.id.at(token.span()))
                        });
                        if let Some(local) = local {
                            msg.labels
                                .push((at, format!("imported from `{module}` here")));
                            Msg::at(local, msg)
                        } else {
                            Msg::at(at, msg)
                        }
                    }
                    Some(_) => return,
                };
                d.module_errors[mi].push(msg);
            });
            d.use_names.push((ModId(mi), it.id.clone(), names));
        }
    }
}
