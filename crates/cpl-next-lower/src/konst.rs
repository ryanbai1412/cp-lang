//! Library consts, each lowered as its own body.
use super::*;

/// Library const `c`'s initializer `tf` lowered as `FuncKey::Const(c)`: a fn of no params
/// whose result link stores in the const's global before main runs.
pub fn lower_const(v: &ItemIn, c: cpl_next_ir::ids::ItemNo, row: &Local, tf: &TypedFn) -> Lowered {
    let mut lw = lw(v);
    let key = FuncKey::Const(c);
    let item = v
        .items
        .konst(cpl_next_decls::decls::ConstId(c))
        .item
        .clone();
    start(&mut lw, key.clone(), &item, tf);
    let body = finish(&mut lw, tf);
    let (sites, origins) = lw.take_sites();
    let func = Func {
        key,
        name: row.name.clone(),
        params: Vec::new(),
        n_captures: 0,
        names: lw.names(&lw.tnames, true),
        temps: temps(
            lw.locals.len(),
            &lw.ttemps,
            Some(&lw.remap),
            &lw.ttemps,
            lw.rows,
        ),
        vars: lw.vars(&lw.var_locals, true),
        locals: std::mem::take(&mut lw.locals),
        body,
        ret: tf.ret.clone(),
        region: None,
        line: lw.lines.program_line(&item.at(tf.body.span)),
        sites,
        origins,
        views: Vec::new(),
        drops: Vec::new(),
        maker: None,
        shown: row.name.clone(),
        guards: Vec::new(),
        instances: Vec::new(),
        declared: Vec::new(),
        fast: None,
    };
    let mut funcs = vec![func];
    funcs.extend(value_intrinsics(&mut lw));
    funcs.append(&mut lw.lambdas);
    Lowered {
        funcs,
        errors: std::mem::take(&mut lw.errors),
        quiet: Vec::new(),
        untyped: lw.untyped,
    }
}
