//! Indexed receivers and arguments lend their cells for the duration of a call.
use super::super::cell::{InCell, Level};
use super::*;

/// Position of a cell in the checked call, after argument reordering.
pub(super) enum LendTarget {
    Receiver,
    Mut(usize),
    Read(usize),
}

impl LendTarget {
    fn argument<'a>(&self, call: &'a mut TExpr) -> Option<&'a mut TArg> {
        match self {
            Self::Receiver => {
                let (TK::Call { recv, .. } | TK::CallTrait { recv, .. }) = &mut call.kind else {
                    return None;
                };
                recv.as_deref_mut()
            }
            Self::Mut(i) | Self::Read(i) => {
                let (TK::Call { args, .. }
                | TK::CallValue { args, .. }
                | TK::CallTrait { args, .. }) = &mut call.kind
                else {
                    return None;
                };
                args.get_mut(*i)
            }
        }
    }
}

/// An indexed receiver or argument whose cell is lent around the call.
pub(crate) struct Lend {
    pub(super) target: LendTarget,
    pub(super) root: TExpr,
    pub(super) keys: Vec<Level>,
    pub(super) at: Span,
    pub(super) ty: Ty,
    /// How many `!`s take the payload of the cell: `mut m[i]!` (decision 776).
    pub(super) unwraps: usize,
}

impl Infer<'_> {
    /// Evaluate receiver keys before any argument setup. The loan itself
    /// opens only after the argument values have been evaluated.
    pub(super) fn receiver_lend(
        &mut self,
        recv: Option<&TArg>,
        pre: &mut Vec<TStmt>,
    ) -> Result<Option<Lend>, Cause> {
        let Some(TArg::Mut(recv)) = recv else {
            return Ok(None);
        };
        if !self.cell_receiver(recv) {
            return Ok(None);
        }
        let (root, keys) = self.receiver_cells(recv, pre)?;
        Ok(Some(Lend {
            target: LendTarget::Receiver,
            root,
            keys,
            at: recv.span,
            ty: recv.ty.clone(),
            unwraps: 0,
        }))
    }

    /// `f(mut a[i])`: the call runs in the region that lends `a[i]`'s cell through its
    /// `IndexGet` role (R05.3.3), each lent index's region holding the next, so ownership
    /// sees every cell the call holds at once (R05.3.4).
    pub(crate) fn lend_args(
        &mut self,
        out: &mut Vec<TStmt>,
        lends: Vec<Lend>,
        call: TExpr,
    ) -> TExpr {
        self.lend_cells(out, lends.into_iter(), call)
    }

    fn lend_cells(
        &mut self,
        out: &mut Vec<TStmt>,
        mut lends: std::vec::IntoIter<Lend>,
        call: TExpr,
    ) -> TExpr {
        let Some(lend) = lends.next() else {
            return call;
        };
        let (ty, span) = (call.ty.clone(), call.span);
        let unit = matches!(self.shallow_ref(&ty), Ty::Unit);
        let tmp = (!unit).then(|| self.temp("$lent", ty.clone()));
        if let Some(tmp) = tmp {
            let unset = TExpr {
                kind: TK::Unset,
                ty: ty.clone(),
                span,
            };
            out.push(TStmt::Let(tmp, unset));
        }
        let inner: InCell<'_, Self> = Box::new(move |this, cell, body| {
            let mut call = call;
            let cell = this.payloads(cell, lend.unwraps);
            this.unify_said(lend.at, &cell.ty, &lend.ty);
            match lend.target.argument(&mut call) {
                Some(arg) => {
                    *arg = match lend.target {
                        LendTarget::Read(_) => TArg::read(cell),
                        LendTarget::Mut(_) => TArg::Mut(cell),
                        LendTarget::Receiver => this.mut_recv(cell, span),
                    }
                }
                None => this.err(lend.at, Msg::internal("a lent index outside a call")),
            }
            let v = this.lend_cells(body, lends, call);
            body.push(match tmp {
                Some(tmp) => {
                    let to = TExpr {
                        kind: TK::Var(tmp),
                        ty: v.ty.clone(),
                        span,
                    };
                    TStmt::Assign(to, v)
                }
                None => TStmt::Expr(v),
            });
        });
        self.through_cell(lend.root, lend.keys, lend.at, out, inner);
        match tmp {
            Some(tmp) => TExpr {
                kind: TK::Var(tmp),
                ty,
                span,
            },
            None => TExpr {
                kind: TK::Unit,
                ty: Ty::Unit,
                span,
            },
        }
    }
}
