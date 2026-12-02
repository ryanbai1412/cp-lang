//! Ownership: what each instance link made reads, writes and holds, and which passed places
//! are copies (spec chapter 5, R7, R9, R10, R12). Before link, `lend` marks which values are lent
//! rather than moved on one body at a time, since link keys an instance by those marks; each body
//! reads what its callees lend from their own answers.
//!
//! A fn's summary names the places it touches: top-level bindings and its own parameters,
//! with the field path kept, so `p.a` and `p.b` do not overlap (R05.8.1). A call through a
//! function value is the join of the closures its set can hold; a set that is a parameter
//! of the fn stays symbolic in the summary and is filled in at each call.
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
mod pointers;
mod shape;
mod show;

/// The variable a place starts at: a top-level one, or a local of the instance.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Root {
    Global(usize),
    Local(usize),
}
/// A variable and a path under it. An element at a computed key is the whole container; one at
/// a literal key is apart from the container's other literal keys (R05.8.2).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Pl {
    pub root: Root,
    pub path: Vec<Step>,
}
/// One step under a variable: a field, or an element at a literal key.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Step {
    Field(usize),
    Key(i64),
    /// An element at the key a local holds: apart from another only where the walk knows the
    /// two keys differ (`if i != j`, R05.8.2).
    At(Root),
}

pub use inputs::Cx;
pub use lend::{mark as lend_marks, LendSig, LendSigs};
/// What one body group, as written, breaks: the `@cache` rule (R05.10.12) and the lender
/// rule (R05.6.3), read on generic IR one body at a time, so the editor says them as typed.
pub fn written<'a>(
    d: &dyn Cx,
    funcs: impl IntoIterator<Item = &'a Func<Ty>>,
) -> Vec<cpl_base::msg::Msg> {
    let funcs: Vec<&Func<Ty>> = funcs.into_iter().collect();
    let mut found = cache::cache_calls(d, &funcs);
    // A trait's required method has no body to check; each impl's has its own.
    let bodied = |f: &&Func<Ty>| !f.key.decl().is_some_and(|g| d.bodiless(g));
    let mut fs: Vec<_> = funcs.iter().copied().filter(bodied).collect();
    fs.sort_by_key(|f| (f.line, &f.shown));
    found.extend(escape::lenders_lend(fs));
    found
}

/// The lend errors (E0602, E0603) of the bodies among `funcs` that name no type parameter,
/// said per item before link (R7), each with its body's key.
pub fn item_lends<'a>(
    d: &'a dyn Cx,
    log: cpl_base::log::Log<'a>,
    funcs: Vec<&'a Func<Ty>>,
    globals: &[cpl_ir::ir::GlobalDecl<Ty>],
) -> Vec<(cpl_ir::ir::FuncKey, cpl_base::msg::Msg)> {
    let tys = globals.iter().map(|g| g.ty.clone()).collect();
    let rows: Vec<_> = globals.iter().map(|g| g.row.clone()).collect();
    let b = generic::Bodies::new(d, log, funcs, tys, &rows);
    let mut errors = Vec::new();
    for i in 0..b.funcs.len() {
        errors.extend(check::body(&b, i).into_iter().map(|m| (i, m)));
    }
    for i in 0..b.funcs.len() {
        errors.extend(escape::escape_item(&b, i).into_iter().map(|m| (i, m)));
    }
    let keyed = errors.into_iter().map(|(i, m)| (b.funcs[i].key.clone(), m));
    keyed.collect()
}
