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
    let got: Vec<_> = (typed.resolved.iter())
        .map(|r| (text_at(&src, "fn use_it", r.at.node), r.to.clone()))
        .collect();
    let want = vec![
        (
            "a",
            check::Resolution::Binds(ty::VarRef::Local(typed.params[0])),
        ),
        (
            "twice",
            check::Resolution::Fn {
                fn_: named("twice"),
                targs: Vec::new(),
            },
        ),
        (
            "a",
            check::Resolution::Var(ty::VarRef::Local(typed.params[0])),
        ),
        (
            "nope",
            check::Resolution::Error {
                wanted: check::Wanted::Value,
            },
        ),
    ];
    assert_eq!(got, want);
}

/// The text of node `id` of the item of `src` that starts with `head`.
fn text_at<'s>(src: &'s str, head: &str, id: cpl_base::ids::NodeId) -> &'s str {
    let at = src.find(head).unwrap();
    let file = cpl_syntax::parse(src);
    let item = (file.items())
        .find(|i| i.span().start as usize == at)
        .unwrap();
    let s = cpl_syntax::SyntaxNode::new_root(item.green().clone()).id_spans()[id.0 as usize];
    &src[at + s.start as usize..at + s.end as usize]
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
        let mut keys: Vec<_> = typed.resolved.iter().map(|r| r.at.clone()).collect();
        let n = keys.len();
        keys.dedup();
        assert_eq!(keys.len(), n, "{token}: {:?}", typed.resolved);
    }
}

/// A concrete walk's body token is one fact: the answer every field's check agrees on, else a
/// `PerField` of each field's (editor/resolution.md R1).
#[test]
fn a_concrete_walk_token_is_one_fact_per_field() {
    let src =
        "struct P(n: Int, s: Str)\nfn use_it(p: P):\n    for f in fields(p): print(f)\nprint(0)\n";
    let typed = checked(src, "use_it");
    let got: Vec<_> = (typed.resolved.iter())
        .map(|r| {
            let text = text_at(src, "fn use_it", r.at.node);
            (text, r.to.answers().len())
        })
        .collect();
    // `print` reads `Show` at `Int`, then at `Str`; `f` is each field's own local.
    assert_eq!(
        got,
        [("p", 1), ("f", 2), ("p", 1), ("print", 2), ("f", 2)],
        "{:?}",
        typed.resolved
    );
}

/// A default's names are recorded once, by the check of the fn that declares it, though each
/// call that leaves the argument out checks its own copy (editor/resolution.md §1).
#[test]
fn a_default_records_its_names_once_where_declared() {
    let src = "fn use_it(n: Int, by: Int -> Int = x => x.abs() + 1) -> Int:\n    by(n)\nprint(use_it(1))\n";
    let typed = checked(src, "use_it");
    let got: Vec<_> = (typed.resolved.iter())
        .map(|r| text_at(src, "fn use_it", r.at.node))
        .collect();
    assert_eq!(
        got,
        ["n", "by", "x", "x", "abs", "by", "n"],
        "{:?}",
        typed.resolved
    );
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
    let got: Vec<_> = (typed.resolved.iter())
        .filter(|r| {
            !matches!(
                r.to,
                check::Resolution::Var(_) | check::Resolution::Binds(_)
            )
        })
        .map(|r| (text_at(&src, "fn use_it", r.at.node), named(&r.to)))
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
    let mut keys: Vec<_> = typed.resolved.iter().map(|r| r.at.clone()).collect();
    keys.dedup();
    assert_eq!(keys.len(), typed.resolved.len(), "{:?}", typed.resolved);
    let mut by_var: std::collections::BTreeMap<String, Vec<(&str, &str)>> = Default::default();
    for r in &typed.resolved {
        let (kind, var) = match &r.to {
            check::Resolution::Binds(v) => ("binds", v),
            check::Resolution::Var(v) => ("reads", v),
            _ => continue,
        };
        let text = text_at(&src, "fn use_it", r.at.node);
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
        vec![("xs", "binds"), ("xs", "reads")],
    ];
    assert_eq!(got, want);
}

/// `a.` with no name yet records a hole right after the `.` that wants a member of `a`'s type,
/// which completion reads (editor/resolution.md §6).
#[test]
fn a_member_hole_records_the_receivers_type() {
    let src = "struct P(x: Int, y: Int)\nimpl P:\n    fn norm(self) -> Int:\n        self.x + self.y\nfn far(self: P) -> Bool:\n    self.x > 9\nfn use_it(p: P) -> Int:\n    let a = p.\n    1\nprint(use_it(P(x: 1, y: 2)))\n";
    let typed = checked(src, "use_it");
    let holes: Vec<_> = (typed.resolved.iter())
        .filter_map(|r| match &r.to {
            check::Resolution::Error {
                wanted: check::Wanted::Member(h),
            } => Some((r.at.node, h.recv.clone(), h.offered.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(holes.len(), 1, "{:?}", typed.resolved);
    assert_eq!(
        text_at(src, "fn use_it", holes[0].0),
        ".",
        "keyed to its `.`"
    );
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
                wanted: check::Wanted::Member(h),
            } => h.offered.iter().map(|o| o.name.clone()).collect(),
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
    let hole = (typed.resolved.iter())
        .find(|r| matches!(r.to, check::Resolution::Error { .. }))
        .unwrap_or_else(|| panic!("{:?}", typed.resolved));
    assert_eq!(text_at(src, "fn use_it", hole.at.node), "xx");
    let offered = offered_at(typed.clone());
    assert!(offered.contains(&"x".to_string()), "{offered:?}");
}

/// `self` read in a method names the method's receiver, a `mut self` one's too (editor
/// sweep: hover and go-to-definition on `self`).
#[test]
fn a_self_read_names_the_receiver() {
    let src = "struct C(n: Int)\nimpl C:\n    fn bump(mut self):\n        self.n += 1\n    fn twice(mut self):\n        self.bump()\nvar c = C(n: 0)\nc.twice()\nprint(c.n)\n";
    let typed = checked(src, "twice");
    let me = typed.self_local.expect("a method has a receiver");
    let selfs: Vec<_> = (typed.resolved.iter())
        .filter(|r| r.to == check::Resolution::Var(ty::VarRef::Local(me)))
        .collect();
    assert_eq!(selfs.len(), 1, "{:?}", typed.resolved);
}

/// Each local read `resolve(item)` decides from scope alone names what the body records: the
/// variable its binder binds (check.md §6.5, K7a).
#[test]
fn resolve_agrees_with_what_the_body_records() {
    let src = "fn use_it(n: Int, xs: List<Int>) -> Int:\n    let k = n + 1\n    var s = 0\n    for x in xs:\n        s += x * k\n    let f = y => y + s\n    match n:\n        0 => f(k)\n        m => m + f(n)\nprint(use_it(1, [2]))\n";
    let reads = agreed_reads(src, "use_it");
    assert_eq!(
        reads,
        ["n", "xs", "s", "x", "k", "y", "s", "n", "f", "k", "m", "f", "n"]
    );
}

/// A name a lend binds and hands on (R05.3.4) reads the block's copy, but its reads name the
/// binder's variable, as `resolve(item)` does.
#[test]
fn a_handed_on_read_names_its_binder() {
    let src = "fn use_it():\n    var a = [1, 2]\n    let p = mut a[0]\n    let m = p + 1\n    p += 1\n    print(a[0], m)\nuse_it()\n";
    let reads = agreed_reads(src, "use_it");
    assert_eq!(reads, ["a", "p", "p", "a", "m"]);
}

/// The local reads `resolve(item)` decides in fn `name` of `src`, each asserted to name the
/// variable the body records its binder binding.
fn agreed_reads<'s>(src: &'s str, name: &str) -> Vec<&'s str> {
    let (db, root) = alone(src, &Roots::std());
    let loaded = crate::front::load(&db, &root);
    let d = decls::collect(
        &db.get::<crate::front::StdDecls>(&()).unwrap().0,
        &loaded.modules,
        &loaded.seen,
        &loaded.prelude,
    );
    let f = d.fns.ids().find(|id| d.f(*id).name == name).unwrap();
    let typed = answered(&db, &root, f).expect("checked");
    let item = (typed.resolved.iter())
        .map(|r| r.at.item.clone())
        .find(|i| *i.name == *name)
        .unwrap();
    let facts = db.get::<crate::front::items::Resolve>(&item).unwrap();
    let to = |id| {
        (typed.resolved.iter())
            .find(|r| r.at.item == item && r.at.node == id)
            .map(|r| r.to.first().clone())
    };
    let head = format!("fn {name}");
    (facts.locals.iter())
        .map(|&(read, binder)| {
            let (text, met) = (text_at(src, &head, read), text_at(src, &head, binder));
            let agree = match (to(read), to(binder)) {
                (Some(check::Resolution::Var(v)), Some(check::Resolution::Binds(b))) => v == b,
                _ => false,
            };
            assert!(
                agree,
                "`{text}` meets `{met}`: {:?} vs {:?}",
                to(read),
                to(binder)
            );
            text
        })
        .collect()
}

/// `if let s = seen` in the copy passed `seen` reads `seen`'s local, but `s` is its own
/// binding: its binder and reads name an alias local, not the parameter.
#[test]
fn an_optional_mut_alias_is_its_own_binding() {
    let src = "fn mark_seen(seen: ?mut List<Bool> = None):\n    if let s = seen:\n        s[0] = true\nvar a = [false]\nmark_seen(seen: mut a)\nmark_seen()\nprint(yes(a[0]))\n";
    let typed = checked(src, "mark_seen");
    let s: Vec<_> = (typed.resolved.iter())
        .filter(|r| {
            &*r.at.item.name == "mark_seen" && text_at(src, "fn mark_seen", r.at.node) == "s"
        })
        .map(|r| r.to.clone())
        .collect();
    let check::Resolution::Binds(v) = &s[0] else {
        panic!("{s:?}")
    };
    assert_eq!(
        s,
        [check::Resolution::Binds(*v), check::Resolution::Var(*v)]
    );
    assert_ne!(*v, ty::VarRef::Local(typed.params[0]));
    let c = compile(src, &Roots::std(), false, None, Checks::CHECKED).expect("compiles");
    assert_eq!(c.run("").output, "YES\n");
}

/// A nested fn's jagged range (`b: 0..a`) reads `a` as a reach, never as an expression: its
/// read still names the parameter's variable (R06.4.1).
#[test]
fn a_jagged_ranges_read_names_its_parameter() {
    let src = "fn zq_outer(m: 0..=9) -> Int:\n    fn h(a: 0..=9, b: 0..a) -> Int = a - b\n    h(m, m - 1)\nprint(zq_outer(3))\n";
    assert_eq!(agreed_reads(src, "zq_outer"), ["a", "a", "b", "m", "m"]);
}

/// `t.P` as a value (`t.P.nth(1)`) reads the binding `t`, as `t.P` written in a type does
/// (R02.9.3).
#[test]
fn an_owned_domains_value_path_reads_its_binding() {
    let src = "struct Tagged<V, P>:\n    at: [P]V\nfn make<V: Domain>(from: V, k: Int) -> Tagged<V, _>:\n    domain O = 0..k\n    Tagged<V, O>(at: [O] o => V.nth(from.ord + o.ord))\ndomain W = 0..10\nfn inner():\n    let t = make(W(0), 2)\n    let q: t.P = t.P.nth(1)\n    print(Int(t.at[q]))\ninner()\n";
    assert_eq!(agreed_reads(src, "inner"), ["t", "t", "q"]);
}

/// A body whose only name is a parameter read still names it: the read scope decides is
/// named from the header though the body recorded nothing else (K7b).
#[test]
fn a_body_reading_only_its_parameter_names_it() {
    let src = "fn zq_twice(n: Int) -> Int:\n    n * 2\nprint(zq_twice(3))\n";
    let typed = checked(src, "zq_twice");
    let n = typed.params[0];
    let reads: Vec<_> = (typed.resolved.iter())
        .filter(|r| r.to == check::Resolution::Var(ty::VarRef::Local(n)))
        .collect();
    assert_eq!(reads.len(), 1, "{:?}", typed.resolved);
}

/// A getter default the fn does not check, as `= self`, still names its receiver: the header's
/// `self` binds it and the read is named from that (K7c).
#[test]
fn a_getter_default_names_its_receiver() {
    let src = "trait Tagged<T>:\n    @get fn tag(self) -> T = self\nimpl Tagged<Int> for Int\nfn tag_of<A: Tagged<Int>>(a: A) -> Int = a.tag\nprint(tag_of(3), tag_of((tag: 4)))\n";
    let typed = checked(src, "tag");
    let got: Vec<_> = (typed.resolved.iter())
        .map(|r| (text_at(src, "trait Tagged", r.at.node), r.to.clone()))
        .collect();
    let me = ty::VarRef::Local(typed.self_local.expect("`tag` has a receiver"));
    let want = [
        ("self", check::Resolution::Binds(me)),
        ("self", check::Resolution::Var(me)),
    ];
    assert_eq!(got, want);
}

/// Only a parameter's own name binds it: a later parameter's type that reads it, as
/// `Str(len: n..=n)`, reads its variable (K7c).
#[test]
fn a_parameter_read_in_a_later_type_is_a_read() {
    let src = "fn fits(n: Int, s: Str(len: n..=n)) -> Int:\n    s.len\nprint(fits(2, \"ab\"))\n";
    let typed = checked(src, "fits");
    let n = ty::VarRef::Local(typed.params[0]);
    let got: Vec<_> = (typed.resolved.iter())
        .filter(|r| text_at(src, "fn fits", r.at.node) == "n")
        .map(|r| r.to.clone())
        .collect();
    let want = [
        check::Resolution::Binds(n),
        check::Resolution::Var(n),
        check::Resolution::Var(n),
    ];
    assert_eq!(got, want);
}
