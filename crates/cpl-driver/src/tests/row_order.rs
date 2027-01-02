//! Hold the collector's exceptions to source order fixed until each
//! order-sensitive lookup has its own comparison (declarations S4a).
use crate::front::{items::Source, queries::Declared, LibManifest, StdDecls};
use cpl_base::ids::{FileId, ItemKey, LibId, PROGRAM};
use cpl_items::decls::{Decls, ModId, SourceOrder};
use std::collections::BTreeSet;

fn differences(order: &SourceOrder, d: &Decls, base: Option<&Decls>, out: &mut BTreeSet<String>) {
    let mut check = |kind: &str, rows: &mut dyn Iterator<Item = (ModId, &ItemKey)>| {
        let mut previous = None;
        for (m, row) in rows {
            let key = order.key(m, row);
            let name = &d.module_names[m.0];
            if let Some((before, module)) = &previous {
                if *before > key {
                    out.insert(format!("{kind}: {module} -> {name}"));
                }
            }
            previous = Some((key, name));
        }
    };
    // The shared std prefix is checked once. Include its last row
    // again to catch an inversion at the boundary of a program layer.
    macro_rules! tables {
        ($($table:ident),*) => {$({
            let first = base.map_or(0, |b| b.$table.len().saturating_sub(1));
            let table = &d.$table;
            let mut rows = (first..table.len()).map(|i| {
                let id = table.id_at(i);
                (table[id].module, table.key(id))
            });
            check(stringify!($table), &mut rows);
        })*};
    }
    tables!(fns, structs, traits, impls, contexts, aliases, consts);
}

#[test]
fn slow_declaration_rows_follow_source_order_except_known_folds() {
    let db = super::warm();
    let std = db.get::<StdDecls>(&()).unwrap().0;
    let manifest = db.get::<LibManifest>(&LibId::Std).unwrap();
    let (modules, _, _) = crate::front::std_reads(&db).unwrap();
    let order = SourceOrder::new(&manifest.module_map, &modules);
    let mut found = BTreeSet::new();
    differences(&order, &std.d, None, &mut found);
    let root = FileId::new(PROGRAM);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/programs");
    let mut checked = 0;
    for file in std::fs::read_dir(dir).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_none_or(|ext| ext != "cp") {
            continue;
        }
        let src = std::fs::read_to_string(path).unwrap();
        db.set::<Source>(root.clone(), src.into()).unwrap();
        let d = db.get::<Declared>(&root).unwrap().0;
        let load = crate::front::load(&db, &root);
        let mut all = load.modules.clone();
        all[..modules.len()].clone_from_slice(&modules);
        let order = SourceOrder::new(&load.module_map, &all);
        differences(&order, &d, Some(&std.d), &mut found);
        checked += 1;
    }
    assert!(checked > 700);
    assert_eq!(found, known_inversions());
}

/// Inversions are observable wherever the first matching declaration
/// wins. Keep the complete list until those lookups migrate.
fn known_inversions() -> BTreeSet<String> {
    let mut expected = BTreeSet::new();
    let mut within = |kind: &str, modules: &str| {
        for name in modules.split_whitespace() {
            expected.insert(format!("{kind}: {name} -> {name}"));
        }
    };
    within(
        "fns",
        "
        lim program std.algebra std.bag std.beats std.bitset std.core std.deque std.derive
        std.domains std.dp std.dsu std.fenwick std.flow std.geometry std.graph std.grid
        std.hash std.hashmap std.heap std.interval std.io std.laws std.lazy std.list
        std.map std.marks std.math std.matrix std.mem std.mod std.ntt std.ops std.optional
        std.pair std.persistent std.pieces std.poly std.prefix std.rand std.range
        std.ranges std.read std.segtree std.seq std.show std.slope std.sparse std.strings
        std.subset std.timetree std.tree std.tuple std.window",
    );
    within(
        "impls",
        "
        program std.algebra std.bag std.beats std.bitset std.core std.deque std.domains
        std.dp std.dsu std.fenwick std.flow std.geometry std.graph std.grid std.hash
        std.hashmap std.heap std.interval std.lazy std.map std.marks std.math std.matrix
        std.mod std.ntt std.optional std.pair std.persistent std.pieces std.poly std.prefix
        std.rand std.range std.ranges std.read std.segtree std.seq std.show std.slope
        std.sparse std.strings std.subset std.timetree std.tree std.tuple std.window",
    );
    within(
        "structs",
        "
        std.algebra std.core std.geometry std.graph std.math std.ntt std.prefix std.seq
        std.timetree std.tree",
    );
    within(
        "traits",
        "
        std.core",
    );
    expected.extend([
        "fns: program -> geo".to_string(),
        "fns: program -> std.core".to_string(),
        "fns: std.window -> std.core".to_string(),
        "impls: program -> std.core".to_string(),
        "impls: std.window -> std.core".to_string(),
        "structs: std.window -> std.core".to_string(),
        "traits: std.window -> std.core".to_string(),
    ]);
    expected
}
