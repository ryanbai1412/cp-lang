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
        no: &[Stmt<Ty>],
        out: &mut Vec<Stmt<Ty>>,
    ) {
        if let TK::Block(ss, Some(tail)) = &c.kind {
            self.lift
                .group_free
                .extend(group_free(self.infos, self.body.in_main, ss));
            self.scoped(|lw| {
                for s in ss {
                    lw.stmt(s, out);
                }
                lw.branch(tail, yes, no, out);
            });
        } else if let Some((t, rest)) = and(c) {
            self.test(t, no, out, |this, then| this.branch(rest, yes, no, then));
        } else {
            self.test(c, no, out, |this, then| {
                let v = this.expr(yes, then);
                this.effect(v, then);
            });
        }
    }
    /// `then` where `Bool` `t` holds and `no` where it doesn't: after a test that leaves, as a
    /// loop's `break` does, `then` follows it unnested.
    fn test(
        &mut self,
        t: &TExpr,
        no: &[Stmt<Ty>],
        out: &mut Vec<Stmt<Ty>>,
        then: impl FnOnce(&mut Self, &mut Vec<Stmt<Ty>>),
    ) {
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

/// `t` and `rest` when `c` is `t && rest`, which the checker writes `if t: rest else: false`.
fn and(c: &TExpr) -> Option<(&TExpr, &TExpr)> {
    let TK::If(t, rest, f) = &c.kind else {
        return None;
    };
    matches!(f.kind, TK::Bool(false)).then_some((&**t, &**rest))
}

/// Whether running `no` leaves the block it is in, so what follows a test that runs it needs no
/// branch of its own: `while true` then stays a loop only `return` leaves.
fn leaves(no: &[Stmt<Ty>]) -> bool {
    ends(no) || matches!(no.last(), Some(Stmt::Break | Stmt::Continue))
}
