//! Ownership (spec chapter 5): `check` checks each item's bodies once where they are written,
//! before link, reading its callees through their signatures (R7) and other bodies through
//! their [`facts`]; `mark_group` marks which values a body lends rather than moves, since link
//! keys an instance by those marks; after link `lower` makes moves, copies, drops and pointer
//! slots explicit and rejects nothing.
use cpl_ir::ir::{sets, Arg, Expr, Func, Hands, Mode, Place, Stmt, Target, EK};
use cpl_ir::last::Last;
use cpl_ir::prog::{CTy, InstKey, Program};
use cpl_ty::ty::*;
use std::collections::BTreeMap;
mod check;
mod drops;
mod escape;
mod facts;
mod generic;
mod inputs;
pub use drops::{expand_calls, expand_calls_by, Member};
mod cache;
mod calls;
mod lower;
pub use lower::{lends, lower, lower_one, views, Callee, Types};
mod lend;
mod lent;
mod pointers;
mod show;
mod steer;

pub use facts::{BodyFacts, Facts, ItemFacts};
pub use inputs::{Cx, ImplShape};
pub use lend::{lent_copy, mark_group, mark_top, signature, LendSig, LendSigs};

/// The bodies of one item (a fn's body and the lambdas it makes, or the top level's), in
/// declaration order, reading every other body through `facts`.
fn bodies<'a>(
    d: &'a dyn Cx,
    log: cpl_base::log::Log<'a>,
    mut funcs: Vec<&'a Func<Ty>>,
    globals: &[cpl_ir::ir::GlobalDecl<Ty>],
    facts: &'a dyn Facts,
) -> generic::Bodies<'a> {
    funcs.sort_by(|a, b| cpl_ir::order::Ordered::cmp_in(&a.key, &b.key, d));
    generic::Bodies::new(d, log, funcs, globals, facts)
}

/// What each of one item's bodies tells the bodies that call it or hold it as a value
/// ([`ItemFacts`]): read from the item's bodies alone, so it changes only with them.
pub fn facts<'a>(
    d: &'a dyn Cx,
    log: cpl_base::log::Log<'a>,
    funcs: Vec<&'a Func<Ty>>,
    globals: &[cpl_ir::ir::GlobalDecl<Ty>],
) -> ItemFacts {
    facts::item(&bodies(d, log, funcs, globals, &facts::Alone))
}

/// Whether calling lambda `key`, one of the item's bodies `funcs`, returns a value borrowing
/// what it uses (R05.10.18), reading the other bodies through `facts`.
pub fn lent_result<'a>(
    d: &'a dyn Cx,
    log: cpl_base::log::Log<'a>,
    funcs: Vec<&'a Func<Ty>>,
    globals: &[cpl_ir::ir::GlobalDecl<Ty>],
    facts: &'a dyn Facts,
    key: &cpl_ir::ir::FuncKey,
) -> bool {
    let b = bodies(d, log, funcs, globals, facts);
    matches!(key, cpl_ir::ir::FuncKey::Lambda(_))
        && b.local(key).is_some_and(|i| check::returns_lent(&b, i))
}

/// The ownership errors of one item's bodies `funcs`, each checked once where it is written,
/// before link, its callees read through their signatures (R7) and every other body through
/// `facts`: the `@cache` rule (R05.10.12), the lender rule (R05.6.3), lends and moves (E0602,
/// E0603), and escapes (R05.10). Each error comes with its rule's pass (0 `@cache`, 1 lenders,
/// 2 lends and moves, 3 escapes), so [`in_order`] puts the errors of items checked apart in
/// one order.
pub fn check<'a>(
    d: &'a dyn Cx,
    log: cpl_base::log::Log<'a>,
    funcs: Vec<&'a Func<Ty>>,
    globals: &[cpl_ir::ir::GlobalDecl<Ty>],
    facts: &'a dyn Facts,
) -> Vec<(u8, cpl_ir::ir::FuncKey, cpl_base::msg::Msg)> {
    let b = bodies(d, log, funcs, globals, facts);
    let pass = |n: u8| move |(k, m)| (n, k, m);
    let mut errors: Vec<_> = (cache::cache_calls(d, &b.funcs).into_iter())
        .map(pass(0))
        .collect();
    // A trait's required method has no body to check; each impl's has its own.
    let bodied = |f: &&Func<Ty>| !f.key.decl().is_some_and(|g| d.bodiless(g));
    let fs: Vec<_> = b.funcs.iter().copied().filter(bodied).collect();
    errors.extend(escape::lenders_lend(fs).into_iter().map(pass(1)));
    for i in 0..b.funcs.len() {
        let key = &b.funcs[i].key;
        errors.extend(check::body(&b, i).into_iter().map(|m| (2, key.clone(), m)));
    }
    for i in 0..b.funcs.len() {
        let key = &b.funcs[i].key;
        errors.extend(
            escape::escape_item(&b, i)
                .into_iter()
                .map(|m| (3, key.clone(), m)),
        );
    }
    errors
}

/// Errors of [`check`] made apart, in the order one check of all their bodies gives.
pub fn in_order(d: &dyn Cx, said: &mut [(u8, cpl_ir::ir::FuncKey, cpl_base::msg::Msg)]) {
    said.sort_by(|a, b| {
        (a.0.cmp(&b.0)).then_with(|| cpl_ir::order::Ordered::cmp_in(&a.1, &b.1, d))
    });
}
