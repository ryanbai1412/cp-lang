//! Ownership (spec chapter 5): `check` checks each body once where it is written, before link, reading its callees through their signatures (R7); `lend_marks` marks
//! which values a body lends rather than moves, since link keys an instance by those marks; after
//! link `lower` makes moves, copies, drops and pointer slots explicit and rejects nothing.
use cpl_ir::ir::{sets, Arg, Expr, Func, Mode, Place, Stmt, Target, EK};
use cpl_ir::last::Last;
use cpl_ir::prog::{CTy, Program};
use cpl_ty::ty::*;
mod check;
mod drops;
mod escape;
mod generic;
mod inputs;
pub use drops::expand_calls;
mod cache;
mod calls;
mod lower;
pub use lower::lower;
mod lend;
mod lent;
mod pointers;
mod show;

pub use inputs::Cx;
pub use lend::{mark as lend_marks, LendSig, LendSigs};
/// The ownership errors of `funcs`, each with its body's key: every body checked once where it
/// is written, before link, its callees read through their signatures (R7): the `@cache` rule
/// (R05.10.12), the lender rule (R05.6.3), lends and moves (E0602, E0603), and escapes (R05.10).
pub fn check<'a>(
    d: &'a dyn Cx,
    log: cpl_base::log::Log<'a>,
    funcs: Vec<&'a Func<Ty>>,
    globals: &[cpl_ir::ir::GlobalDecl<Ty>],
) -> Vec<(cpl_ir::ir::FuncKey, cpl_base::msg::Msg)> {
    // Bodies in declaration order, so the errors' order is the program's, never the caller's.
    let mut funcs = funcs;
    funcs.sort_by(|a, b| cpl_ir::order::Ordered::cmp_in(&a.key, &b.key, d));
    let mut errors = cache::cache_calls(d, &funcs);
    // A trait's required method has no body to check; each impl's has its own.
    let bodied = |f: &&Func<Ty>| !f.key.decl().is_some_and(|g| d.bodiless(g));
    let mut fs: Vec<_> = funcs.iter().copied().filter(bodied).collect();
    fs.sort_by_key(|f| (f.line, &f.shown));
    errors.extend(escape::lenders_lend(fs));
    let tys = globals.iter().map(|g| g.ty.clone()).collect();
    let rows: Vec<_> = globals.iter().map(|g| g.row.clone()).collect();
    let b = generic::Bodies::new(d, log, funcs, tys, &rows);
    for i in 0..b.funcs.len() {
        let key = &b.funcs[i].key;
        errors.extend(check::body(&b, i).into_iter().map(|m| (key.clone(), m)));
    }
    for i in 0..b.funcs.len() {
        let key = &b.funcs[i].key;
        errors.extend(
            escape::escape_item(&b, i)
                .into_iter()
                .map(|m| (key.clone(), m)),
        );
    }
    errors
}
