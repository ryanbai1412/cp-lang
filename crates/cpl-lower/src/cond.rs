//! A condition and what runs under it, its bindings in scope only there.
use super::{group_free, Lw};
use cpl_check::{TExpr, TK};
use cpl_ir::ir::{ends, Stmt, EK};
use cpl_ty::ty::Ty;

impl Lw<'_> {
    /// `yes` where condition `c` holds and `no` where it doesn't. A `let` in `c` binds where
    /// its test passed and everything that reads the name runs under that test, so no flag
    /// carries a test out past the branch that set the name.
    pub(super) fn branch(
        &mut self,
        c: &TExpr,
        yes: &TExpr,
        result: Option<usize>,
        no: &[Stmt<Ty>],
        out: &mut Vec<Stmt<Ty>>,
    ) {
        self.test(c, no, out, &mut |lw, then| lw.arm(yes, result, then));
    }

    /// Lower a binding condition as paths to the successful continuation.
    /// In `p | q`, failing p tries q, but failing a guard after p has matched
    /// must go straight to the next arm.
    fn test(
        &mut self,
        t: &TExpr,
        no: &[Stmt<Ty>],
        out: &mut Vec<Stmt<Ty>>,
        then: &mut dyn FnMut(&mut Self, &mut Vec<Stmt<Ty>>),
    ) {
        if let TK::Block(ss, Some(tail)) = &t.kind {
            self.lift
                .group_free
                .extend(group_free(self.infos, self.body.in_main, ss));
            return self.scoped(|lw| {
                for s in ss {
                    lw.stmt(s, out);
                }
                lw.test(tail, no, out, then);
            });
        }
        if let TK::If(c, a, b) = &t.kind {
            if matches!(b.kind, TK::Bool(false)) {
                return self.test(c, no, out, &mut |lw, yes| lw.test(a, no, yes, then));
            }
            if binds(t) {
                let mut other = Vec::new();
                self.scoped(|lw| lw.test(b, no, &mut other, then));
                return self.test(c, &other, out, &mut |lw, yes| lw.test(a, no, yes, then));
            }
        }
        if matches!(t.kind, TK::Bool(false)) {
            return out.extend_from_slice(no);
        }
        let v = self.expr(t, out);
        let g = if let TK::HasBound(b, r) = &t.kind {
            Some((b.clone(), r.tr, r.args.clone(), true))
        } else {
            None
        };
        self.guarded(g, |lw| {
            if matches!(v.kind, EK::Bool(true)) {
                then(lw, out);
            } else if leaves(no) {
                out.push(Stmt::If(v, vec![], no.to_vec()));
                then(lw, out);
            } else {
                let mut yes = Vec::new();
                then(lw, &mut yes);
                out.push(Stmt::If(v, yes, no.to_vec()));
            }
        });
    }
}

/// Whether running `no` leaves the block it is in, so what follows a test that runs it needs no
/// branch of its own: `while true` then stays a loop only `return` leaves.
fn leaves(no: &[Stmt<Ty>]) -> bool {
    ends(no) || matches!(no.last(), Some(Stmt::Break | Stmt::Continue))
}

/// A pattern condition binds under its successful tests. Keep the arm
/// using those names inside the tests even when the if produces a value.
pub(super) fn binds(c: &TExpr) -> bool {
    if let TK::If(t, a, b) = &c.kind {
        return binds(t) || binds(a) || binds(b);
    }
    matches!(c.kind, TK::Block(..))
}
