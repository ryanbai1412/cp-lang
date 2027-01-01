//! Loops, generators and lenders, including jumps that cross callback boundaries.

use crate::func::Locals;
use crate::tokens::{self, c, joined, Name, C};
use crate::{Ctx, Emit, Inner, Leave};
use cpl_ir::ir::*;
use cpl_ir::prog::CTy;

impl Emit<'_> {
    /// The counter assignments of a range loop can go in the for header.
    /// The built-in comma sequences them, including the end flag before
    /// the wrapping increment of an inclusive range.
    fn counter_step(&self, step: &[Stmt<CTy>]) -> Option<C> {
        let mut updates = Vec::new();
        for st in step {
            let Stmt::Assign(p, e) = st else {
                return None;
            };
            if !matches!(e.ty, CTy::Int | CTy::Bool)
                || !matches!(e.kind, EK::Intr(..))
                || self.trap_line(e) != 0
            {
                return None;
            }
            updates.push(c!("{} = {}", self.place(p), self.assigned(p, e)));
        }
        Some(joined(&updates, ","))
    }

    pub(super) fn loop_body(
        &self,
        mut body: &[Stmt<CTy>],
        step: &[Stmt<CTy>],
        s: &mut C,
        locals: &mut Locals,
        ctx: Ctx,
    ) {
        // Leading guards run in order on each turn, up to the first break.
        // A guard needing a diagnostic line stays in the body.
        let mut guards = Vec::new();
        while let [Stmt::If(test, yes, no), rest @ ..] = body {
            if !yes.is_empty()
                || !matches!(no.as_slice(), [Stmt::Break])
                || self.trap_line(test) != 0
            {
                break;
            }
            guards.push(self.expr(test));
            body = rest;
        }
        let (update, jump) = match self.counter_step(step) {
            Some(update) => (update, None),
            None => {
                locals.label += 1;
                (C::default(), Some(locals.label))
            }
        };
        stmt!(s, "for (; {}; {}) {{", joined(&guards, "&&"), update);
        let inner = Inner::Loop(jump);
        // A continue may jump over declarations in the loop body.
        if jump.is_some() {
            stmt!(s, "{{");
        }
        self.block(body, s, locals, Ctx { inner, ..ctx });
        if let Some(me) = jump {
            stmt!(s, "}} {}:;", tokens::text(format!("next{me}")));
            let inner = Inner::None;
            self.block(step, s, locals, Ctx { inner, ..ctx });
        }
        stmt!(s, "}}");
    }

    /// A lender's `lend`: the caller's code runs on the cell, and a way it left is kept for
    /// after the lender's own code. A steered generator's item is its own place, which the
    /// loop writes in turn; the generator stops as soon as the loop leaves, as at a `yield`.
    pub(crate) fn lend_out(&self, p: &Place, ctx: Ctx) -> C {
        let mut s = C::default();
        match (self.hands.get(), ctx.in_lambda) {
            (Some(Hands::Steered), true) => stmt!(
                s,
                "{{ int c = body({}); if (c) {{ cpl_code = c; return 2; }} }}",
                self.place(p)
            ),
            (Some(Hands::Steered), false) => {
                stmt!(s, "{{ int c = body({}); if (c) return c; }}", self.place(p))
            }
            (Some(Hands::Owned | Hands::Lent | Hands::Cell) | None, _) => {
                stmt!(s, "cpl_code = body({});", self.place(p))
            }
        }
        s
    }
    /// A tail lender returns the destination by reference. For a plain
    /// local, bind the source by reference too: C++17 would read the RHS
    /// of `cell() = x` before calling the lender, which can change x.
    /// Literal assignments need no such ordering. Neither form changes
    /// the caller's active line or needs a scope for the returned reference.
    fn store(&self, var: usize, body: &[Stmt<CTy>], cell: C) -> Option<C> {
        let [Stmt::Assign(Place::Local(dest), value)] = body else {
            return None;
        };
        if var != *dest || self.stores(&value.ty) || value.ty == CTy::Unit {
            return None;
        }
        let mut out = C::default();
        if matches!(value.kind, EK::Int(_) | EK::Bool(_) | EK::F64(_)) {
            stmt!(out, "{} = {};", cell, self.expr(value));
        } else if let EK::Copy(Place::Local(src)) = value.kind {
            if src == var || self.locals.get()[src] != self.locals.get()[var] {
                return None;
            }
            stmt!(out, "cpl_store({}, {});", cell, Name::Local(src));
        } else {
            return None;
        }
        Some(out)
    }

    /// The callback result says how it left: 0 went on, 1 broke, 2 returned,
    /// 3 continued a loop around a lend. A tail lender can hand the cell
    /// straight back when the callback has no jump out of its body.
    pub(crate) fn region(&self, st: &Stmt<CTy>, s: &mut C, locals: &mut Locals, ctx: Ctx) {
        let Stmt::Region {
            target: Target::Inst(f),
            args,
            var,
            lend,
            body,
            ..
        } = st
        else {
            unreachable!("a canonical region call")
        };
        let vt = &self.names[&self.locals_of(*f, *lend)];
        let a: Vec<C> = args.iter().map(|a| self.arg(a)).collect();
        if self.tail[*f] {
            let cell = c!("{}({})", Name::Fn(*f), joined(&a, ","));
            if let Some(store) = self.store(*var, body, cell) {
                s.push(store);
                return;
            }
        }
        stmt!(s, "{{");
        let start = s.0.len();
        let jumps = leaves(body, false);
        if self.tail[*f] && !jumps {
            self.save_line(s);
            stmt!(
                s,
                "{}& {} = {}({});",
                vt,
                Name::Local(*var),
                Name::Fn(*f),
                joined(&a, ",")
            );
            self.block(body, s, locals, ctx);
            locals.region(*var, start..s.0.len());
        } else {
            let steered = matches!(self.funcs[*f].region, Some((Hands::Steered, _)));
            let by = if *lend || steered { "&" } else { "" };
            stmt!(
                s,
                "auto code = [&]({}{} {}) -> int {{",
                vt,
                by,
                Name::Local(*var)
            );
            self.save_line(s);
            s.push(self.item_release(*var, *lend));
            self.block(
                body,
                s,
                locals,
                Ctx {
                    inner: Inner::Region(*lend),
                    in_lambda: true,
                    ..ctx
                },
            );
            locals.region(*var, start..s.0.len());
            stmt!(s, "return 0;");
            stmt!(s, "}};");
            let call = self.region_call(*f, a);
            if jumps {
                stmt!(s, "int c = {};", call);
                stmt!(s, "if (c == 2) {}", self.leave(Leave::Return, ctx));
                if *lend && !matches!(ctx.inner, Inner::None) {
                    stmt!(s, "if (c == 1) {}", self.leave(Leave::Break, ctx));
                    stmt!(s, "if (c == 3) {}", self.leave(Leave::Continue, ctx));
                }
            } else {
                stmt!(s, "{};", call);
            }
        }
        stmt!(s, "}}");
    }

    /// The call of generator or lender `f` on `a` with the caller's code as `code`. A lender in
    /// `tail_lenders` returns its cell for `code` to take: there, the code can leave the call.
    fn region_call(&self, f: usize, mut a: Vec<C>) -> C {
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
fn leaves(b: &[Stmt<CTy>], in_loop: bool) -> bool {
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
