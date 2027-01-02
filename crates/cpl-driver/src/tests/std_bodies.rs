//! Std's bodies checked a group at a time (contract 03): each group's answer is what checking
//! every module alone, under a program that loads it, says of that module.

use super::*;

/// Every std module's diagnostics are the same from its group, checked over std alone, as
/// from a program that loads only that module and checks its bodies.
#[test]
fn slow_a_std_group_checked_alone_says_what_each_module_does() {
    let db = Db::default();
    crate::front::set_std(&db, &crate::front::host::std_texts(None)).unwrap();
    let text = |ds: &[Diag]| ds.iter().map(|d| d.to_string()).collect::<Vec<String>>();
    let whole: std::collections::HashMap<usize, Vec<String>> =
        (crate::std_unchecked_by_module(&db, None, Checks::CHECKED))
            .into_iter()
            .map(|(m, ds)| (m, text(&ds)))
            .collect();
    assert!(
        whole.len() > 30,
        "std has {} modules to compare",
        whole.len()
    );
    let loaded = crate::front::load_std(&db);
    let declared = db.get::<crate::front::queries::StdDeclared>(&()).unwrap().0;
    assert_eq!(declared.program, cpl_items::decls::NO_PROGRAM);
    assert_eq!(declared.module_names.len(), loaded.modules.len());
    assert!(!loaded.index.contains_key(PROGRAM));
    let groups = db.get::<crate::front::StdComponents>(&()).unwrap();
    let mut wrong = Vec::new();
    for c in 0..groups.len() {
        for (m, ds) in crate::std_group_unchecked(&db, c, None, Checks::CHECKED) {
            let (alone, by_module) = (text(&ds), whole.get(&m).cloned().unwrap_or_default());
            if alone != by_module {
                let only = |a: &[String], b: &[String]| -> Vec<String> {
                    a.iter().filter(|x| !b.contains(x)).cloned().collect()
                };
                wrong.push(format!(
                    "std module {m}: group only {:?}\n  module only {:?}",
                    only(&alone, &by_module),
                    only(&by_module, &alone)
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// W3: a std body reads nothing of the program that loads it (R08.5.2: no orphan impls), so the
/// answer of each body in a module a program loads is the one std's own scope gives, and every
/// program can share it.
fn compare_std_bodies(name: &str) {
    let dir = env!("CARGO_MANIFEST_DIR");
    let mut differ = vec![];
    let path = format!("{dir}/../../tests/v02-snapshot/{name}/port.cp");
    let (db, root) = alone(&std::fs::read_to_string(path).unwrap(), &Roots::std());
    let build = Build::program(None, Checks::CHECKED);
    let _ = crate::compile(&db, &root, false, &build, None);
    let std = db.get::<crate::front::queries::StdDeclared>(&()).unwrap().0;
    let seen = crate::front::queries::loaded(&db, &crate::linked::Scope::Program(root.clone()))
        .seen
        .clone();
    let loads = |f: &cpl_ty::ty::FnId| seen.get(std.f(*f).module.0).copied().unwrap_or(false);
    for f in std
        .fns
        .ids()
        .filter(|f| loads(f) && crate::answered_alone(&*std, *f))
    {
        let at = |scope, tops| db.get::<crate::linked::Body>(&(scope, build.clone(), tops, f));
        let program = at(crate::linked::Scope::Program(root.clone()), true).ok();
        if program != at(crate::linked::Scope::Std, false).ok() {
            differ.push(format!("{name}: {}", std.f(f).name));
        }
    }
    assert!(
        differ.is_empty(),
        "{} differ: {:?}",
        differ.len(),
        &differ[..differ.len().min(12)]
    );
}

// Give nextest each independent program so it can distribute the three builds.
#[test]
fn slow_std_bodies_under_cco23p5() {
    compare_std_bodies("cco23p5");
}

#[test]
fn slow_std_bodies_under_cco16p3() {
    compare_std_bodies("cco16p3");
}

#[test]
fn slow_std_bodies_under_ccc19s4() {
    compare_std_bodies("ccc19s4");
}
