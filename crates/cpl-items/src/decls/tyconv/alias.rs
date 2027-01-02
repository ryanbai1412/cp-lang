//! A use of an alias: its written type converted where it is declared, with the use's
//! arguments for its generics.

use super::*;

pub(in crate::decls) fn alias(
    cx: &mut TyCx,
    id: AliasId,
    name: &str,
    a: Vec<Ty>,
    errors: &mut Vec<Msg>,
) -> Ty {
    let env = cx.env;
    let decl = env.alias(id);
    if a.len() != decl.generics.len() {
        let (takes, found) = (decl.generics.len(), a.len());
        return type_arg_count(&cx.item, name, takes, found, errors);
    }
    // An alias defined by itself is E0323 where it is declared (`alias_cycles`).
    if cx.expanding.contains(&id) {
        return Ty::Error(items_said(&decl.at.item, 0));
    }
    let mut expanding = cx.expanding.clone();
    expanding.push(id);
    let none = Default::default();
    let names = |n: Sym| decl.names.get(&n).copied();
    let mut inner = TyCx {
        outer: cx.outer,
        args: Some(&a),
        expanding,
        scoped: if decl.program { cx.scoped } else { &unscoped },
        rows: cx.rows,
        ret_slots: cx.ret_slots,
        drawn: cx.drawn,
        next_set: cx.next_set,
        field_sets: cx.field_sets.reborrow(),
        top_ranges: cx.top_ranges.as_deref_mut(),
        ..TyCx::new(
            &decl.at.item,
            &decl.generics,
            &names,
            env,
            cx.syms,
            if decl.program {
                cx.doms
            } else {
                Doms::of(&none)
            },
        )
    };
    let Some(ty) = crate::syntax_ref::cast(env.node(&decl.ty)) else {
        return Ty::Error(items_said(&decl.at.item, 0));
    };
    let t = conv(&mut inner, &ty, errors);
    (cx.ret_slots, cx.next_set) = (inner.ret_slots, inner.next_set);
    t
}
