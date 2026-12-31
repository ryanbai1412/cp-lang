//! Each std module and the diagnostics it has when every one of its fns is checked, not
//! only those a program reaches: std as a program (suite 4 of plan/end-state.toml).

use super::*;

/// Each of `db`'s std modules' diagnostics, in `StdModules` order: its group's bodies checked
/// over std alone, each group once.
pub(crate) fn std_unchecked(
    db: &Db,
    judge: Option<&Judge>,
    checks: Checks,
) -> Vec<(String, Vec<Diag>)> {
    let groups = match db.get::<crate::front::StdComponents>(&()) {
        Ok(x) => x,
        Err(e) => return vec![(modules::STD.into(), vec![Diag::internal(&e)])],
    };
    let index = match db.get::<crate::front::StdIndexed>(&()) {
        Ok(x) => x,
        Err(e) => return vec![(modules::STD.into(), vec![Diag::internal(&e)])],
    };
    let mut by = vec![Vec::new(); index.names.len()];
    let mut nowhere = Vec::new();
    for d in (0..groups.len()).flat_map(|c| std_group_said(db, c, judge, checks).1) {
        let m = (index.names.iter()).position(|n| Some(n.as_str()) == said_in(&d).as_deref());
        let into = m.map_or(&mut nowhere, |m| &mut by[m]);
        if !into.contains(&d) {
            into.push(d);
        }
    }
    (index.names.iter().zip(by))
        .filter(|(m, _)| Some(*m) != index.prelude_module.as_ref())
        .map(|(m, ds)| (m.clone(), ds))
        .chain((!nowhere.is_empty()).then(|| (modules::STD.into(), nowhere)))
        .collect()
}

/// The std module a diagnostic is in: its file, or the module it names.
fn said_in(d: &Diag) -> Option<String> {
    (d.at.as_ref().map(|a| a.file.clone())).or(d.module.clone())
}

/// Checks each of `db`'s std modules as the program that only uses it, in a file named for
/// it, which it sets and removes again: what each group checked alone must say.
#[cfg(test)]
pub(crate) fn std_unchecked_by_module(
    db: &Db,
    judge: Option<&Judge>,
    checks: Checks,
) -> Vec<(usize, Vec<Diag>)> {
    let index = match db.get::<crate::front::StdIndexed>(&()) {
        Ok(x) => x,
        Err(e) => return vec![(0, vec![Diag::internal(&e)])],
    };
    (index.names.iter().enumerate())
        .filter(|(_, m)| Some(*m) != index.prelude_module.as_ref())
        .map(|(i, m)| {
            let root = FileId::new(m);
            let ds = std_unchecked_in(db, &root, m, judge, checks);
            match db.remove::<Source>(&root) {
                Ok(()) => (i, ds),
                Err(e) => (i, vec![Diag::internal(&e)]),
            }
        })
        .collect()
}

/// The diagnostics of std group `c`'s own modules, by `StdModules` place: every
/// body of the group checked over std alone, with no program to reach or to slice it.
#[cfg(test)]
pub(crate) fn std_group_unchecked(
    db: &Db,
    c: usize,
    judge: Option<&Judge>,
    checks: Checks,
) -> Vec<(usize, Vec<Diag>)> {
    let (own, ds) = std_group_said(db, c, judge, checks);
    let index = match db.get::<crate::front::StdIndexed>(&()) {
        Ok(i) => i,
        Err(e) => return vec![(0, vec![Diag::internal(&e)])],
    };
    (own.into_iter())
        .map(|i| {
            let m = index.names[i].as_str();
            let mine = |d: &&Diag| said_in(d).as_deref() == Some(m);
            (i, ds.iter().filter(mine).cloned().collect())
        })
        .collect()
}

/// Std group `c`'s own modules, by `StdModules` place, and every diagnostic checking all
/// their bodies over std alone gives, wherever it is: one in another module or in none is
/// still said.
fn std_group_said(
    db: &Db,
    c: usize,
    judge: Option<&Judge>,
    checks: Checks,
) -> (Vec<usize>, Vec<Diag>) {
    let got = (db.get::<crate::front::StdIndexed>(&()))
        .and_then(|i| Ok((i, db.get::<crate::front::StdComponents>(&())?)));
    let (index, groups) = match got {
        Ok(x) => x,
        Err(e) => return (Vec::new(), vec![Diag::internal(&e)]),
    };
    let own: Vec<usize> = (groups[c].modules.iter().copied())
        .filter(|&i| Some(&index.names[i]) != index.prelude_module.as_ref())
        .collect();
    let loaded = crate::front::load_std(db);
    let d = match db.get::<linked::StdDeclared>(&()) {
        Ok(d) => d.0,
        Err(e) => return (Vec::new(), vec![Diag::internal(&e)]),
    };
    let at: Vec<decls::ModId> = (own.iter())
        .filter_map(|&i| d.module_names.iter().position(|n| *n == index.names[i]))
        .map(decls::ModId)
        .collect();
    let build = Build::program(judge.cloned(), checks);
    let keyed = linked::DbKeyed::std(db, &build);
    let values = keyed.values();
    let fns = (d.fns.ids())
        .filter(|&id| at.contains(&d.f(id).module))
        .collect();
    let bodies = crate::check_cx::DbBodies::new(db, &linked::Scope::Std);
    let said = match said::said_alone(db, (&linked::Scope::Std, &build), &*d, &*d, &keyed, fns) {
        Ok(said) => said,
        Err(e) => return (Vec::new(), vec![Diag::internal(&e)]),
    };
    let mut t = checker(
        crate::CheckCx {
            d: &d,
            bodies: &bodies,
            consts: &values,
            keyed: &keyed,
        },
        build,
        Some(crate::Seed { top: &[] }),
    )
    .finish();
    t.msgs.extend(check::top_decided(&keyed, &t.typed.calls));
    // A std item's own errors wait for a program to reach it; checked alone, they are said.
    let mine = |m: decls::ModId| at.contains(&m);
    let kept: Vec<_> = ((d.fns.ids().filter(|&i| mine(d.f(i).module)))
        .flat_map(|i| d.item_errors.of_fn(i).iter()))
    .chain(
        (d.structs.ids().filter(|&i| mine(d.s(i).module)))
            .flat_map(|i| d.item_errors.of_struct(i).iter()),
    )
    .chain(
        (d.traits.ids().filter(|&i| mine(d.traits[i].module)))
            .flat_map(|i| d.item_errors.of_trait(i).iter()),
    )
    .chain(at.iter().flat_map(|m| d.module_errors[m.0].iter()))
    .cloned()
    .collect();
    let ds: Vec<Diag> = (said::staged(Stage::Decls, &d.errors, &loaded, &[]).into_iter())
        .chain(said::staged(Stage::Decls, &kept, &loaded, &[]))
        .chain(said::staged(Stage::Check, &t.msgs, &loaded, &[]))
        .chain(said::staged(Stage::Check, &said, &loaded, &[]))
        .collect();
    (own, ds)
}

#[cfg(test)]
fn std_unchecked_in(
    db: &Db,
    root: &FileId,
    m: &str,
    judge: Option<&Judge>,
    checks: Checks,
) -> Vec<Diag> {
    if let Err(e) = db.set::<Source>(root.clone(), format!("use {m}\n").into()) {
        return vec![Diag::internal(&e)];
    }
    let loaded = crate::front::load(db, root);
    let d = match db.get::<linked::Declared>(root) {
        Ok(d) => d.0,
        Err(e) => return vec![Diag::internal(&e)],
    };
    let at = (d.module_names.iter())
        .position(|n| n == m)
        .map(decls::ModId);
    let build = Build::program(judge.cloned(), checks);
    let keyed = linked::DbKeyed::program(db, root, &build);
    let values = keyed.values();
    let scope = linked::Scope::Program(root.clone());
    let bodies = crate::check_cx::DbBodies::new(db, &scope);
    let fns = (d.fns.ids())
        .filter(|&id| at == Some(d.f(id).module))
        .collect();
    let said = match said::said_alone(db, (&scope, &build), &*d, &*d, &keyed, fns) {
        Ok(said) => said,
        Err(e) => return vec![Diag::internal(&e)],
    };
    let mut t = checker(
        crate::CheckCx {
            d: &d,
            bodies: &bodies,
            consts: &values,
            keyed: &keyed,
        },
        build,
        Some(crate::Seed { top: &d.statements }),
    )
    .finish();
    t.msgs.extend(check::top_decided(&keyed, &t.typed.calls));
    let ds = (said::staged(Stage::Decls, &d.errors, &loaded, &[]).into_iter())
        .chain(said::staged(Stage::Check, &t.msgs, &loaded, &[]))
        .chain(said::staged(Stage::Check, &said, &loaded, &[]));
    let own = |d: &Diag| {
        d.at.as_ref()
            .map(|a| a.file.as_str())
            .or(d.module.as_deref())
            == Some(m)
    };
    ds.filter(own).collect()
}
