//! `Session::census`: the generated-code counts `cpl-dev code` prints.

/// `cpl-dev code`'s counts name what each fn's optimized code costs. An explicit `.clone()`
/// adds a heap copy to the fn that calls it; the same program without it has one fewer. An
/// index is a bounds check in the fn that reads the cell, and a list's storage is made where
/// std reserves it. Arithmetic on plain values counts none of these.
#[test]
fn the_census_counts_a_copy_a_bounds_check_and_an_allocation() {
    let census = |src: &str| {
        let snap = crate::facade::Snapshot::new(crate::facade::World::Closed);
        let s = crate::facade::Session::open(snap.with_file("program.cp", src));
        s.census("program.cp", false)
            .unwrap_or_else(|ds| panic!("{ds:?}"))
    };
    let of = |rows: &[(String, cpl_ir::census::Census)], fun: &str| {
        (rows.iter().find(|(l, _)| l == fun))
            .unwrap_or_else(|| panic!("no {fun}: {rows:?}"))
            .1
    };
    let head = "let n = read<Int>()\nvar a = [n, 2]\n";
    let cloned = census(&format!(
        "{head}let b = a.clone()\na.push(3)\nprint(b.len, a.len)\n"
    ));
    let alone = census(&format!("{head}a.push(3)\nprint(a.len)\n"));
    let (c, a) = (of(&cloned, "main"), of(&alone, "main"));
    assert_eq!(c.copies, a.copies + 1, "{c:?} {a:?}");
    // check signals.perf: the planted copy grows only its fn; `clone<Int>` copies `Int`s, which
    // hold no storage, and moves out the list it builds.
    let grew: Vec<&str> = (cloned.iter())
        .filter(|(l, c)| alone.iter().all(|(m, a)| m != l || a.copies < c.copies))
        .filter(|(_, c)| c.copies > 0)
        .map(|(l, _)| l.as_str())
        .collect();
    assert_eq!(grew, ["main"], "{cloned:?} {alone:?}");
    assert_eq!(of(&alone, "reserve<Int>").allocs, 1);
    let index = census(&format!("{head}print(a[n])\n"));
    assert_eq!(of(&index, "get<Int>").bounds, 1);
    let plain = of(&census("let n = read<Int>()\nprint(n + 1)\n"), "main");
    assert_eq!(
        (plain.copies, plain.bounds, plain.allocs),
        (0, 0, 0),
        "{plain:?}"
    );
}
