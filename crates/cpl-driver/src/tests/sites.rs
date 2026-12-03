//! What a lowered fn keeps of its source: local names and each node's site.

use super::*;

/// A lowered fn's locals keep their source names, so what reads the IR can name them.
#[test]
fn a_lowered_local_keeps_its_name() {
    let src =
        "fn f(xs: List<Int>) -> Int:\n    let total = xs[0] + xs[1]\n    total\nprint(f([1, 2]))\n";
    let f = front(src, &Roots::std(), None, Checks::CHECKED);
    assert!(f.diags.is_empty(), "{:?}", f.diags);
    let g = (f.top.funcs.iter().chain(&f.written))
        .find(|g| g.name == "f" && g.line != 0)
        .expect("f is lowered");
    assert_eq!(g.names.len(), g.locals.len());
    for n in ["xs", "total"] {
        assert!(g.names.iter().any(|m| m == n), "{n} in {:?}", g.names);
    }
}
/// A lowered expression keeps the node it came from, so what reads the IR can place it.
#[test]
fn a_lowered_expr_keeps_its_site() {
    let src = "fn f(xs: List<Int>) -> Int:\n    xs[0] + xs[1]\nprint(f([1, 2]))\n";
    let f = front(src, &Roots::std(), None, Checks::CHECKED);
    assert!(f.diags.is_empty(), "{:?}", f.diags);
    let g = (f.top.funcs.iter().chain(&f.written))
        .find(|g| g.name == "f" && g.line != 0)
        .expect("f is lowered");
    let ret = (g.body.iter())
        .find_map(|s| match s {
            ir::Stmt::Return(Some(e)) => Some(e),
            _ => None,
        })
        .expect("f returns");
    let at = &g.sites[ret.site as usize];
    assert_ne!(ret.site, 0);
    assert_eq!(
        (at.item.name.as_ref(), at.span.end - at.span.start),
        ("f", "xs[0] + xs[1]".len() as u32)
    );
}
/// A default is lowered where it is written: its sites are in its fn's item, not the caller's.
#[test]
fn a_default_argument_keeps_the_sites_of_its_fn() {
    let src = "fn f(x: Int, g: Int -> Int = v => v + 1) -> Int:\n    g(x)\nprint(f(1))\n";
    let f = front(src, &Roots::std(), None, Checks::CHECKED);
    assert!(f.diags.is_empty(), "{:?}", f.diags);
    let main = (f.top.funcs.iter().chain(&f.written))
        .find(|g| g.key == ir::FuncKey::Main)
        .expect("main is lowered");
    let lambda = src.find("v => v + 1").unwrap() - src.find("fn f").unwrap();
    assert!(
        (main.sites.iter())
            .any(|at| at.item.name.as_ref() == "f" && at.span.start as usize == lambda),
        "{:?}",
        main.sites
    );
}
/// A lowered loop keeps the node of its body, where a message on the whole loop is placed.
#[test]
fn a_lowered_loop_keeps_its_body_site() {
    let src = "fn f(n: Int) -> Int:\n    var i = 0\n    while i < n:\n        i += 1\n    i\nprint(f(3))\n";
    let f = front(src, &Roots::std(), None, Checks::CHECKED);
    assert!(f.diags.is_empty(), "{:?}", f.diags);
    let g = (f.top.funcs.iter().chain(&f.written))
        .find(|g| g.name == "f" && g.line != 0)
        .expect("f is lowered");
    let site = (g.body.iter())
        .find_map(|s| match s {
            ir::Stmt::Loop(_, _, s) => Some(*s),
            _ => None,
        })
        .expect("f loops");
    assert_ne!(site, 0);
    assert_eq!(g.sites[site as usize].item.name.as_ref(), "f");
}
/// A lowered walk keeps the node of its body, where a message on the whole walk is placed.
#[test]
fn a_lowered_walk_keeps_its_body_site() {
    let src = "fn f(xs: List<Int>) -> Int:\n    var s = 0\n    for x in xs:\n        s += x\n    s\nprint(f([1, 2]))\n";
    let f = front(src, &Roots::std(), None, Checks::CHECKED);
    assert!(f.diags.is_empty(), "{:?}", f.diags);
    let g = (f.top.funcs.iter().chain(&f.written))
        .find(|g| g.name == "f" && g.line != 0)
        .expect("f is lowered");
    let (site, body) = (g.body.iter())
        .find_map(|s| match s {
            ir::Stmt::Region {
                site, body_site, ..
            } => Some((*site, *body_site)),
            _ => None,
        })
        .expect("f walks xs");
    assert!(body != 0 && body != site);
    assert_eq!(g.sites[body as usize].item.name.as_ref(), "f");
}
