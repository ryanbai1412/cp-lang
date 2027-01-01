//! Library consts, each lowered as its own body.
use super::*;

/// Library const `c`'s initializer `tf` lowered as `FuncKey::Const(c)`: a fn of no params
/// whose result link stores in the const's global before main runs.
pub fn lower_const(v: &ItemIn, c: cpl_base::ids::ItemNo, row: &Local, tf: &TypedFn) -> Lowered {
    let mut lw = lw(v);
    let key = FuncKey::Const(c);
    let item = v.items.konst(cpl_items::decls::ConstId(c)).item.clone();
    start(&mut lw, key.clone(), &item, tf);
    let body = finish(&mut lw, tf);
    let func = lw.take_frame().into_func(
        &lw.body,
        lw.rows,
        Head {
            key,
            name: row.name.clone(),
            params: Vec::new(),
            n_captures: 0,
            body,
            ret: tf.ret.clone(),
            region: None,
            written: crate::written(&item.at(tf.body.span)),
            maker: None,
            shown: row.name.clone(),
            guards: Vec::new(),
            owned_result: false,
            moving: false,
            fast: None,
            named: Named::Own,
        },
    );
    let mut funcs = vec![func];
    funcs.extend(intrinsic::value_intrinsics(&mut lw));
    funcs.append(&mut lw.out.lambdas);
    Lowered {
        funcs,
        errors: std::mem::take(&mut lw.out.errors),
        globals: Vec::new(),
        lambda_locals: lw.out.lambda_locals,
        reaches: lw.asked,
    }
}
