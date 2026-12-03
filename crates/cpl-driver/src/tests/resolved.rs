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
    let got: Vec<_> = (typed.resolved.iter())
        .map(|r| (r.at, r.to.clone()))
        .collect();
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
                wanted: check::Wanted::Value,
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
