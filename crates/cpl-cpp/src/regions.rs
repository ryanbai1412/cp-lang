//! Lender calls (`Stmt::Region`) whose callee returns the cell it lends, so the caller's code
//! runs after the call, in place.

use crate::tokens::{c, joined, Name, C};
use crate::{Ctx, Emit};
use cpl_ir::ir::*;
use cpl_ir::prog::CTy;

impl Emit<'_> {
    /// A lender's `lend`: the caller's code runs on the cell, and a way it left is kept for
    /// after the lender's own code. A steered generator's item is its own place, which the
    /// loop writes in turn; the generator stops as soon as the loop leaves, as at a `yield`.
    pub(crate) fn lend_out(&self, p: &Place, ctx: Ctx) -> C {
        let mut s = C::default();
        match (self.hands.get(), ctx.in_lambda) {
            (Some(Hands::Steered), true) => stmt!(
                s,
                "{{ int c = body({}); cpl_at = cpl_was; if (c) {{ cpl_code = c; return 2; }} }}",
                self.place(p)
            ),
            (Some(Hands::Steered), false) => stmt!(
                s,
                "{{ int c = body({}); cpl_at = cpl_was; if (c) return c; }}",
                self.place(p)
            ),
            (Some(Hands::Owned | Hands::Lent | Hands::Cell) | None, _) => {
                stmt!(s, "cpl_code = body({});", self.place(p))
            }
        }
        s
    }
    /// A call of a lender in `tail_lenders`: the lender has nothing left to run after its lend,
    /// so the caller's code runs after it returns the cell, in place: no closure, nothing whose
    /// address is taken.
    pub(crate) fn cell_region(&self, st: &Stmt<CTy>, s: &mut C, label: &mut usize, ctx: Ctx) {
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
        let vt = &self.names[&self.locals_of(*f, *lend)];
        let a: Vec<C> = args.iter().map(|a| self.arg(a)).collect();
        stmt!(s, "{{");
        stmt!(
            s,
            "{}& {} = {}({});",
            vt,
            Name::Local(*var),
            Name::Fn(*f),
            joined(&a, ",")
        );
        self.block(body, s, label, ctx);
        stmt!(s, "}}");
    }

    /// The call of generator or lender `f` on `a` with the caller's code as `code`. A lender in
    /// `tail_lenders` returns its cell for `code` to take: there, the code can leave the call.
    pub(crate) fn region_call(&self, f: usize, mut a: Vec<C>) -> C {
        if self.tail[f] {
            return c!("code({}({}))", Name::Fn(f), joined(&a, ","));
        }
        a.push("code".into());
        c!("{}({})", Name::Fn(f), joined(&a, ","))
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
