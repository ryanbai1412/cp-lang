//! Ownership's walk of generic bodies before link: the check of each item.

use super::*;

/// A walk over `p`'s bodies, nothing settled yet.
pub(super) fn walker<'a, T: Stage>(
    d: &'a dyn Cx,
    p: &'a dyn Shape<T>,
    globals: &'a [cpl_next_ir::ir::GlobalRow],
) -> Walk<'a, T> {
    let keyed = |pick: &dyn Fn(cpl_next_ty::ty::FnId) -> bool| -> BTreeSet<usize> {
        (0..p.len())
            .filter(|&i| {
                let key = p.get(i).map(|f| &f.key);
                matches!(key, Some(FuncKey::Decl(f) | FuncKey::Ctx(f, _)) if pick(*f))
            })
            .collect()
    };
    // A literal the program wrote (`[a, b]` through the `@literal("[]")` impl, `"s"` through
    // `@role(str_literal)`) is the program's value, not a call's temporary (R07.5.10).
    let literals = keyed(&|f| d.literal_maker(f));
    // A method's result is cut from its receiver; a fresh value passed to any other parameter
    // moves in, unless the signature says the result `lends` it.
    let receivers = keyed(&|f| d.has_receiver(f));
    Walk {
        d,
        b: Body::default(),
        p,
        globals,
        sums: BTreeMap::new(),
        cur: p.main(),
        next: 0,
        borrowed: BTreeSet::new(),
        literals,
        receivers,
        copies: BTreeSet::new(),
        hidden: BTreeSet::new(),
        last: cpl_next_ir::last::Last::default(),
        report: false,
        generic: false,
        errors: vec![],
        binds: vec![],
    }
}

/// What the bodies among `b` that `outside` does not answer do through their captures and to
/// top-level state, settled, and, when `report`, each such body's ownership errors.
pub(crate) fn walk_items(
    d: &dyn Cx,
    b: &crate::generic::Bodies,
    rows: &[cpl_next_ir::ir::GlobalRow],
    outside: &std::collections::BTreeMap<FuncKey, Summary>,
    report: bool,
) -> (
    std::collections::BTreeMap<FuncKey, Summary>,
    Vec<(usize, Msg)>,
) {
    let mut w = walker(d, b as &dyn Shape<Ty>, rows);
    let key = |i: usize| &b.funcs[i].key;
    for i in 0..b.funcs.len() {
        if let Some(s) = outside.get(key(i)) {
            w.sums.insert(i, s.clone());
        }
    }
    let order: Vec<usize> = (w.order().into_iter())
        .filter(|&i| !outside.contains_key(key(i)))
        .collect();
    w.generic = true;
    w.settle(&order);
    w.report = true;
    let mut errors = Vec::new();
    for &i in order.iter().filter(|_| report) {
        let n = w.errors.len();
        w.instance(i);
        errors.extend(w.errors.drain(n..).map(|m| (i, m)));
    }
    let sums = (order.iter())
        .filter_map(|&i| Some((key(i).clone(), w.sums.get(&i)?.clone())))
        .collect();
    (sums, errors)
}
