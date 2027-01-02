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
    /// The loan a lender at the root needs for its own receiver.
    pub(super) receiver: Option<Box<Lend>>,
    pub(super) root: TExpr,
    pub(super) keys: Vec<Level>,
    pub(super) at: Span,
    pub(super) ty: Ty,
    /// How many `!`s take the payload of the cell: `mut m[i]!` (decision 776).
    pub(super) unwraps: usize,
}

impl Infer<'_> {
    /// Prepare an explicit mutable argument in written order. Its slot
    /// is where the parameter receives the place after named arguments move.
    pub(super) fn mut_lend(
        &mut self,
        expr: &next::Expr,
        slot: usize,
        unwraps: usize,
        ty: &Ty,
    ) -> Result<arg::CellArg, Cause> {
        let at = self.at(expr);
        let mut setup = Vec::new();
        let (root, keys) = self.hoist_place(expr, &mut setup)?;
        let (root, receiver) = self.prepare_lend(root, &mut setup, true)?;
        // A direct lender already determines its cell. Resolve generic
        // bounds before the call is built around it.
        if keys.is_empty() && unwraps == 0 {
            if let Some(elem) = self.lent_type(&root) {
                self.unify_said(at, &elem, ty);
            }
        }
        let loan = Lend {
            target: LendTarget::Mut(slot),
            receiver,
            root,
            keys,
            at,
            ty: ty.clone(),
            unwraps,
        };
        Ok((setup, loan))
    }

    /// In `bump(mut rows[i()].last(j()), k())` evaluate i and j before k.
    /// Keep the loans for rows[i] and last's result nested around bump.
    fn prepare_lend(
        &mut self,
        root: TExpr,
        setup: &mut Vec<TStmt>,
        argument: bool,
    ) -> Result<(TExpr, Option<Box<Lend>>), Cause> {
        if !self.is_lender(&root) {
            return Ok((root, None));
        }
        let mut pre = Vec::new();
        let mut call = self.args_first(root, &mut pre);
        let receiver = self.receiver_lend(&call, &mut pre)?;
        // Leave simple lender keys in the call until stage_arguments knows
        // whether a later operand can change them. R10 needs their names.
        let defer = argument
            && setup.is_empty()
            && matches!(&call.kind, TK::Call { args, .. } if args.iter().all(|arg| match arg {
                TArg::Mut(_) => true,
                TArg::Value(_, v) => super::super::expr::pure(v),
            }));
        if !defer {
            self.save_lender_args(&mut call, &mut pre);
        }
        setup.splice(0..0, pre);
        Ok((call, receiver.map(Box::new)))
    }

    pub(super) fn save_lender_args(&mut self, call: &mut TExpr, pre: &mut Vec<TStmt>) {
        if let TK::Call { args, .. } = &mut call.kind {
            for arg in args {
                if let TArg::Value(_, value) = arg {
                    if !self.can_defer_read(value) {
                        pre.push(self.hold_in_place("$arg", value));
                    }
                }
            }
        }
    }

    /// Evaluate receiver keys before any argument setup. The loan itself
    /// opens only after the argument values have been evaluated.
    pub(crate) fn receiver_lend(
        &mut self,
        call: &TExpr,
        setup: &mut Vec<TStmt>,
    ) -> Result<Option<Lend>, Cause> {
        let (TK::Call { recv, .. } | TK::CallTrait { recv, .. }) = &call.kind else {
            return Ok(None);
        };
        let Some(TArg::Mut(recv)) = recv.as_deref() else {
            return Ok(None);
        };
        let (root, keys) = if self.cell_receiver(recv) {
            let mut pre = Vec::new();
            let path = self.receiver_cells(recv, &mut pre)?;
            setup.splice(0..0, pre);
            path
        } else if self.is_lender(recv.projection_root()) {
            let (root, fields) = recv.projected_fields();
            let levels = if fields.is_empty() {
                Vec::new()
            } else {
                vec![Level {
                    fields,
                    keys: Vec::new(),
                }]
            };
            (root.clone(), levels)
        } else {
            return Ok(None);
        };
        let (root, receiver) = self.prepare_lend(root, setup, false)?;
        Ok(Some(Lend {
            target: LendTarget::Receiver,
            receiver,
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
        // A lender's consumer opens the receiver and the returned place
        // together. Closing the receiver here would lose the returned loan.
        let mut lends = lends;
        if !self.is_lender(&call) {
            match self.receiver_lend(&call, out) {
                Ok(Some(receiver)) => lends.insert(0, receiver),
                Ok(None) => {}
                Err(said) => return Self::error_said(call.span, said),
            }
        }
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
        let inner: InCell<'_, Self> = Box::new(move |this, call, body| {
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
        self.with_lend(lend, call, out, inner);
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

    /// Substitute the selected cell for this argument. A value call and
    /// a lender differ in what must run before the cell can be released.
    pub(crate) fn with_lend(
        &mut self,
        lend: Lend,
        call: TExpr,
        out: &mut Vec<TStmt>,
        use_call: InCell<'_, Self>,
    ) {
        let span = call.span;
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
            use_call(this, call, body);
        });
        if let Some(receiver) = lend.receiver {
            let enter: InCell<'_, Self> = Box::new(move |cx, root, body| {
                cx.through_cell(root, lend.keys, lend.at, body, inner);
            });
            self.with_lend(*receiver, lend.root, out, enter);
        } else {
            self.through_cell(lend.root, lend.keys, lend.at, out, inner);
        }
    }
}
