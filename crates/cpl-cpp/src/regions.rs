//! Lender calls (`Stmt::Region`) whose callee returns the cell it lends, so the caller's code
//! runs after the call, in place.

use crate::{Ctx, Emit};
use cpl_ir::ir::*;
use cpl_ir::prog::CTy;

impl Emit<'_> {
    /// A call of a lender in `tail_lenders`: the lender has nothing left to run after its lend,
    /// so the caller's code runs after it returns the cell, in place: no closure, nothing whose
    /// address is taken.
    pub(crate) fn cell_region(
        &self,
        st: &Stmt<CTy>,
        depth: usize,
        s: &mut String,
        label: &mut usize,
        ctx: Ctx,
    ) {
        let Stmt::Region {
            target: Target::Inst(f),
            args,
            var,
            lend,
            body,
            ..
        } = st
        else {
            unreachable!("a lender's call")
        };
        let pad = "    ".repeat(depth);
        let vt = &self.names[&self.locals_of(*f, *lend)];
        let a: Vec<String> = args.iter().map(|a| self.arg(a)).collect();
        put_line!(s, "{pad}{{");
        put_line!(s, "{pad}    {vt}& l{var} = f{f}({});", a.join(", "));
        self.block(body, depth + 1, s, label, ctx);
        put_line!(s, "{pad}}}");
    }

    /// The call of generator or lender `f` on `a` with the caller's code as `code`. A lender in
    /// `tail_lenders` returns its cell for `code` to take: there, the code can leave the call.
    pub(crate) fn region_call(&self, f: usize, mut a: Vec<String>) -> String {
        if self.tail[f] {
            return format!("code(f{f}({}))", a.join(", "));
        }
        a.push("code".to_string());
        format!("f{f}({})", a.join(", "))
    }
}

/// Lenders whose code ends by lending a cell of a value their caller holds, with no other way
/// out and no stack guard of their own: each returns the cell, and its caller's code runs after
/// the call, where it would have run at the `LendOut`.
pub(crate) fn tail_lenders(
    funcs: &[Func<CTy>],
    stack: &cpl_ir::run::Stack,
    recursive: &[bool],
) -> Vec<bool> {
    fn hands_off(s: &Stmt<CTy>) -> bool {
        match s {
            Stmt::Walk { gen, .. } => match *gen {},
            Stmt::LendOut(_) | Stmt::Yield(_) | Stmt::Return(_) | Stmt::Region { .. } => true,
            Stmt::If(_, a, b) | Stmt::Loop(a, b, _) => a.iter().chain(b).any(hands_off),
            Stmt::Switch(_, arms) => arms.iter().flatten().any(hands_off),
            Stmt::Let(..)
            | Stmt::Assign(..)
            | Stmt::Expr(_)
            | Stmt::Break
            | Stmt::Continue
            | Stmt::Check { .. }
            | Stmt::Drop(_)
            | Stmt::Event(_)
            | Stmt::Fact(_) => false,
        }
    }
    // The cell outlives the call: the place is reached from a param taken by reference.
    fn held(f: &Func<CTy>, p: &Place) -> bool {
        match p {
            Place::Walked(gen, ..) => match *gen {},
            Place::Field(b, _) | Place::Variant(b, _) | Place::Through(b) | Place::Slot(b, _) => {
                held(f, b)
            }
            Place::Local(l) => (f.params.iter().enumerate()).any(|(k, (q, m))| {
                q == l && (m.lent() || f.views.get(k).copied().unwrap_or(false))
            }),
            Place::Global(_) => true,
            Place::Deref(_) => false,
            Place::Named(c) => match *c {},
        }
    }
    (funcs.iter().enumerate())
        .map(|(i, f)| {
            let (Some((Hands::Cell, _)), Some((Stmt::LendOut(p), rest))) =
                (&f.region, f.body.split_last())
            else {
                return false;
            };
            !recursive[i] && !stack.checked(i) && !rest.iter().any(hands_off) && held(f, p)
        })
        .collect()
}

/// Whether running `b` can leave it other than at its end: a jump out of it, a return, a yield.
pub(crate) fn leaves(b: &[Stmt<CTy>], in_loop: bool) -> bool {
    b.iter().any(|s| match s {
        Stmt::Walk { gen, .. } => match *gen {},
        Stmt::Return(_) | Stmt::Yield(_) | Stmt::LendOut(_) => true,
        Stmt::Break | Stmt::Continue => !in_loop,
        Stmt::If(_, a, c) => leaves(a, in_loop) || leaves(c, in_loop),
        Stmt::Loop(a, c, _) => leaves(a, true) || leaves(c, true),
        Stmt::Switch(_, arms) => arms.iter().any(|a| leaves(a, in_loop)),
        Stmt::Region { body, .. } => leaves(body, false),
        Stmt::Let(..)
        | Stmt::Assign(..)
        | Stmt::Expr(_)
        | Stmt::Check { .. }
        | Stmt::Drop(_)
        | Stmt::Event(_)
        | Stmt::Fact(_) => false,
    })
}
