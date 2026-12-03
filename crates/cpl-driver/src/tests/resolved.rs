//! What a checked body says each of its name tokens resolved to (editor/resolution.md).

use super::*;

/// A body records each bare name it reads once, in source order, with what it resolved to,
/// and a name it could not find as an error with what its place accepts (editor/resolution.md
/// R1, R4).
#[test]
fn a_body_records_what_each_bare_name_resolved_to() {
    let body = "twice(a) + nope";
    let item = format!("fn use_it(a: Int) -> Int:\n    {body}\n");
    let src = format!("fn twice(x: Int) -> Int:\n    x * 2\n\n{item}\nprint(use_it(1))\n");
    let (db, root) = alone(&src, &Roots::std());
    let loaded = crate::front::load(&db, &root);
    let d = decls::collect(
        &db.get::<crate::front::StdDecls>(&()).unwrap().0,
        &loaded.modules,
        &loaded.seen,
        &loaded.prelude,
    );
    let named = |n: &str| d.fns.ids().find(|id| d.f(*id).name == n).unwrap();
    let typed = answered(&db, &root, named("use_it")).expect("use_it is checked");
    let at = |w: &str| {
        let s = (item.find(body).unwrap() + body.find(w).unwrap()) as u32;
        cpl_diag::Span::new(s, s + w.len() as u32)
    };
    let mut got: Vec<_> = (typed.resolved.iter())
        .map(|r| (r.at, r.to.clone()))
        .collect();
    // `nope` offers the module's fns, std's among them, checked here and dropped below.
    for (_, to) in &mut got {
        if let check::Resolution::Error {
            wanted: check::Wanted::Value { offered },
        } = to
        {
            let names: Vec<_> = offered.iter().map(|o| o.name.as_str()).collect();
            assert!(
                names.contains(&"twice") && names.contains(&"use_it"),
                "{names:?}"
            );
            assert!(names.is_sorted(), "{names:?}");
            offered.clear();
        }
    }
    let want = vec![
        (
            at("twice"),
            check::Resolution::Fn {
                fn_: named("twice"),
                targs: Vec::new(),
            },
        ),
        (
            at("a"),
            check::Resolution::Var(ty::VarRef::Local(typed.params[0])),
        ),
        (
            at("nope"),
            check::Resolution::Error {
                wanted: check::Wanted::Value {
                    offered: Vec::new(),
                },
            },
        ),
    ];
    assert_eq!(got, want);
}

/// The checked body of fn `name` in `src`, a program checked against std.
fn checked(src: &str, name: &str) -> check::TypedFn {
    let (db, root) = alone(src, &Roots::std());
    let loaded = crate::front::load(&db, &root);
    let d = decls::collect(
        &db.get::<crate::front::StdDecls>(&()).unwrap().0,
        &loaded.modules,
        &loaded.seen,
        &loaded.prelude,
    );
    let f = d.fns.ids().find(|id| d.f(*id).name == name).unwrap();
    answered(&db, &root, f).unwrap_or_else(|| panic!("{name} is checked"))
}

/// Text the checker checks more than once (a value then a place, a per-call copy, a field
/// walk) still records at most one fact per token (editor/resolution.md R1, §4).
#[test]
fn text_checked_twice_resolves_once() {
    let cases = [
        // A receiver lent through its index: checked as a value, then as a place.
        (
            "fn use_it() -> ?Int:\n    var ps: List<List<Int>> = [[1, 2], [3]]\n    ps[0].pop()\n",
            "ps[0]",
        ),
        // A read of a cell of what the call lends: checked as a value, then as a place.
        (
            "fn bump(mut d: Int, s: Int):\n    d += s\nfn use_it(i: 0..2, j: 0..2):\n    var c = [1, 2]\n    bump(mut c[i], c[j])\n",
            "c[j]",
        ),
        // A jagged parameter's type is opened again at each call.
        (
            "fn use_it(m: 0..=9) -> Int:\n    fn h(a: 0..=9, b: 0..a) -> Int = a - b\n    h(m, m - 1)\n",
            "0..a",
        ),
        // A field walk checks its body once per field.
        (
            "struct P(x: Int, y: Int)\nfn use_it(p: P) -> P:\n    P(x + 1 for x in fields(p))\n",
            "x + 1",
        ),
    ];
    for (src, token) in cases {
        let typed = checked(&format!("{src}print(0)\n"), "use_it");
        let mut keys: Vec<_> = typed.resolved.iter().map(|r| r.at).collect();
        let n = keys.len();
        keys.dedup();
        assert_eq!(keys.len(), n, "{token}: {:?}", typed.resolved);
    }
}

/// A member token records the field it reads or the method it calls, a getter included
/// (editor/resolution.md §2).
#[test]
fn a_member_records_its_field_or_method() {
    let body = "p.y + xs.len + xs.sum()";
    let src = format!(
        "struct P(x: Int, y: Int)\nfn use_it(p: P, xs: List<Int>) -> Int:\n    {body}\nprint(use_it(P(x: 1, y: 2), [3]))\n"
    );
    let (db, root) = alone(&src, &Roots::std());
    let loaded = crate::front::load(&db, &root);
    let d = decls::collect(
        &db.get::<crate::front::StdDecls>(&()).unwrap().0,
        &loaded.modules,
        &loaded.seen,
        &loaded.prelude,
    );
    let f = d.fns.ids().find(|id| d.f(*id).name == "use_it").unwrap();
    let typed = answered(&db, &root, f).expect("use_it is checked");
    let named = |r: &check::Resolution| match r {
        check::Resolution::Field { index, .. } => format!("field {index}"),
        check::Resolution::Method { fn_, .. } => format!("method {}", d.f(*fn_).name),
        other => format!("{other:?}"),
    };
    // Spans are relative to the item that holds them.
    let start = (src.find(body).unwrap() - src.find("fn use_it").unwrap()) as u32;
    let got: Vec<_> = (typed.resolved.iter())
        .filter(|r| !matches!(r.to, check::Resolution::Var(_)))
        .map(|r| {
            (
                &body[(r.at.start - start) as usize..(r.at.end - start) as usize],
                named(&r.to),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            ("y", "field 1".into()),
            ("len", "method len".into()),
            ("sum", "method sum".into())
        ]
    );
}

/// Each binder token records the variable it declares, and each use of it the same variable
/// (editor/resolution.md R3): `let`, `var`, a `for` item and a destructured part.
#[test]
fn a_binder_and_its_uses_name_one_variable() {
    let body = "let a = 1\n    var s = a\n    for x in xs:\n        s += x\n    let (p, q) = (s, a)\n    p + q";
    let src = format!("fn use_it(xs: List<Int>) -> Int:\n    {body}\nprint(use_it([1]))\n");
    let typed = checked(&src, "use_it");
    let start = src.find(body).unwrap() as u32 - src.find("fn use_it").unwrap() as u32;
    let mut keys: Vec<_> = typed.resolved.iter().map(|r| r.at).collect();
    keys.dedup();
    assert_eq!(keys.len(), typed.resolved.len(), "{:?}", typed.resolved);
    let mut by_var: std::collections::BTreeMap<String, Vec<(&str, &str)>> = Default::default();
    for r in &typed.resolved {
        let (kind, var) = match &r.to {
            check::Resolution::Binds(v) => ("binds", v),
            check::Resolution::Var(v) => ("reads", v),
            _ => continue,
        };
        let text = &body[(r.at.start - start) as usize..(r.at.end - start) as usize];
        by_var
            .entry(format!("{var:?}"))
            .or_default()
            .push((text, kind));
    }
    let mut got: Vec<_> = by_var.into_values().collect();
    got.sort();
    let want = vec![
        vec![("a", "binds"), ("a", "reads"), ("a", "reads")],
        vec![("p", "binds"), ("p", "reads")],
        vec![("q", "binds"), ("q", "reads")],
        vec![("s", "binds"), ("s", "reads"), ("s", "reads")],
        vec![("x", "binds"), ("x", "reads")],
        vec![("xs", "reads")],
    ];
    assert_eq!(got, want);
}

/// `a.` with no name yet records a hole right after the `.` that wants a member of `a`'s type,
/// which completion reads (editor/resolution.md §6).
#[test]
fn a_member_hole_records_the_receivers_type() {
    let src = "struct P(x: Int, y: Int)\nimpl P:\n    fn norm(self) -> Int:\n        self.x + self.y\nfn far(self: P) -> Bool:\n    self.x > 9\nfn use_it(p: P) -> Int:\n    let a = p.\n    1\nprint(use_it(P(x: 1, y: 2)))\n";
    let typed = checked(src, "use_it");
    let after = (src.find("p.\n").unwrap() + 2 - src.find("fn use_it").unwrap()) as u32;
    let holes: Vec<_> = (typed.resolved.iter())
        .filter_map(|r| match &r.to {
            check::Resolution::Error {
                wanted: check::Wanted::Member { recv, offered },
            } => Some((r.at, recv.clone(), offered.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(holes.len(), 1, "{:?}", typed.resolved);
    assert_eq!(holes[0].0, cpl_diag::Span::new(after, after));
    assert!(matches!(holes[0].1, ty::Ty::Struct(..)), "{:?}", holes[0].1);
    let offered: Vec<&str> = holes[0].2.iter().map(|o| o.name.as_str()).collect();
    for name in ["x", "y", "norm", "far"] {
        assert!(offered.contains(&name), "{name} not in {offered:?}");
    }
    for name in ["push", "use_it"] {
        assert!(!offered.contains(&name), "{name} in {offered:?}");
    }
}

/// A list receiver offers its library methods and getters, and a type parameter the fns of
/// its bounds: each answered by the lookup a written name takes (complete.md §1a).
#[test]
fn a_member_hole_offers_what_the_lookup_resolves() {
    let src = "fn f(xs: List<Int>) -> Int:\n    let a = xs.\n    1\nprint(f([1]))\n";
    let offered = offered_at(checked(src, "f"));
    for name in ["len", "push", "sum"] {
        assert!(
            offered.contains(&name.to_string()),
            "{name} not in {offered:?}"
        );
    }
    assert!(!offered.contains(&"f".to_string()), "{offered:?}");
    let src = "fn g<T: Ord>(t: T) -> Int:\n    let a = t.\n    1\nprint(g(1))\n";
    let offered = offered_at(checked(src, "g"));
    assert!(offered.contains(&"cmp".to_string()), "{offered:?}");
    assert!(!offered.contains(&"len".to_string()), "{offered:?}");
}

fn offered_at(typed: check::TypedFn) -> Vec<String> {
    (typed.resolved.iter())
        .flat_map(|r| match &r.to {
            check::Resolution::Error {
                wanted: check::Wanted::Member { offered, .. },
            } => offered.iter().map(|o| o.name.clone()).collect(),
            _ => Vec::new(),
        })
        .collect()
}

/// A member name the receiver lacks records what it wanted, so completion offers the members
/// whose names extend what was typed (complete.md §4).
#[test]
fn an_unknown_member_records_what_its_receiver_offers() {
    let src = "struct P(x: Int, y: Int)\nfn use_it(p: P) -> Int:\n    p.xx\nprint(use_it(P(x: 1, y: 2)))\n";
    let typed = checked(src, "use_it");
    let start = src.find("fn use_it").unwrap();
    let name = (src.find("xx").unwrap() - start) as u32;
    let hole = (typed.resolved.iter())
        .find(|r| matches!(r.to, check::Resolution::Error { .. }))
        .unwrap_or_else(|| panic!("{:?}", typed.resolved));
    assert_eq!(hole.at, cpl_diag::Span::new(name, name + 2));
    let offered = offered_at(typed.clone());
    assert!(offered.contains(&"x".to_string()), "{offered:?}");
}
