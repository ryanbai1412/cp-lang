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
