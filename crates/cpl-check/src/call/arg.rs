//! A call's arguments as the checker reads them.
use super::*;

/// One argument of a call: written (`f(x)`, `f(k: x)`, `f(mut x)`), given by a form that
/// calls a member for the program, as `..r without (u, v)` does, or checked already, as
/// `g[i].m(x)` checks `x` before it lends the cell.
#[derive(Clone)]
pub(crate) struct CallArg {
    pub label: Option<String>,
    pub value: ArgValue,
    pub mutable: bool,
    pub at: Span,
    /// Where the source writes its label; a label a form gives has none.
    pub label_at: Option<Span>,
    /// Its label token's id, when the source writes one.
    pub label_id: Option<NodeId>,
    /// Its own id, when the source writes it: where a punned `by:` reads its variable.
    pub id: Option<NodeId>,
}

/// What an argument gives.
#[derive(Clone)]
pub(crate) enum ArgValue {
    Written(next::Expr),
    Checked(Box<TExpr>),
    /// `f(by:)`: the variable its label names.
    Punned,
    /// The parser found it missing and has said so.
    Missing,
}

impl Infer<'_> {
    /// `by:` of `f(by:)`: the variable `by`, read as a name written there would be.
    pub(super) fn punned(&mut self, a: &CallArg, want: Option<&Ty>) -> TExpr {
        self.name_value(a.label.as_deref().unwrap_or_default(), want, a.at, a.id)
    }

    /// Only exchange adjacent scalar reads. Moving a call, or crossing another
    /// argument, could change the order of effects even when the types fit.
    fn fits_swapped(&mut self, arg: &CallArg, param: &Formal<'_>) -> bool {
        if arg.label.is_some()
            || arg.mutable
            || param.mutable
            || param.variadic
            || !matches!(param.why, Why::Param(..))
            || !matches!(
                param.ty,
                Ty::Int | Ty::Bool | Ty::Char | Ty::U64 | Ty::I128 | Ty::F64
            )
        {
            return false;
        }
        let Some(x @ (next::Expr::Name(_) | next::Expr::Literal(_))) = arg.written() else {
            return false;
        };
        if matches!(x, next::Expr::Literal(l) if l.pieces().is_some()) {
            return false;
        }
        self.probe(|cx| {
            let v = cx.expr(x, None);
            cx.shallow(&v.ty) == param.ty
                && matches!(
                    v.kind,
                    TK::Var(_) | TK::Int(_) | TK::Bool(_) | TK::Float(_) | TK::CharOf(_)
                )
        })
    }

    pub(super) fn check_swap(
        &mut self,
        i: usize,
        args: &[CallArg],
        slot: &[Option<usize>],
        formals: &[Formal<'_>],
        typed: &mut [Option<TArg>],
    ) {
        use cpl_diag::msgs::check as m;
        let direct = |k: usize| {
            let Ty::Error(Cause::Said(d)) = &typed[k].as_ref()?.expr().ty else {
                return None;
            };
            (d.item == self.b.item).then_some(d)
        };
        let (Some(left), Some(right)) = (direct(i), direct(i + 1)) else {
            return;
        };
        let (x, y) = (args[i].value_at(), args[i + 1].value_at());
        let plain = |k: u32, at| {
            self.sink.msgs().get(k as usize).is_some_and(|d| {
                d.code == cpl_diag::codes::TYPE_MISMATCH
                    && d.at.as_ref() == Some(&self.b.item.at(at))
                    && d.help.is_none()
                    && d.fixes.is_empty()
                    && d.labels.is_empty()
            })
        };
        if right.k != left.k + 1 || !plain(left.k, x) || !plain(right.k, y) {
            return;
        }
        let param = |k| slot.iter().position(|s| *s == Some(k)).map(|p| &formals[p]);
        let (Some(a), Some(b)) = (param(i), param(i + 1)) else {
            return;
        };
        if a.ty == b.ty || !self.fits_swapped(&args[i], b) || !self.fits_swapped(&args[i + 1], a) {
            return;
        }
        let (first, second) = (self.text(x), self.text(y));
        let (ta, tb) = (self.show(&a.ty), self.show(&b.ty));
        let help = m::SWAP_VALUES.say(&[&first, &second]);
        let edits = vec![(self.b.item.at(x), second), (self.b.item.at(y), first)];
        let Some(msg) = self.sink.join_last_pair(left.k) else {
            return;
        };
        msg.text = m::SWAPPED_ARGUMENTS.say(&[&ta, &tb]);
        msg.labels
            .push((self.b.item.at(y), m::SWAPPED_SECOND.say(&[&ta])));
        msg.help = Some(help.clone());
        msg.fixes.push(cpl_base::msg::Fix::new(help, edits));
        typed[i + 1] = Some(TArg::read(Self::error_said(y, Cause::Said(left.clone()))));
    }
}

impl CallArg {
    pub(crate) fn of(a: &next::Arg) -> CallArg {
        let label = a.label().map(|t| t.text().to_string());
        CallArg {
            mutable: a.is_mut(),
            label_at: a.label().map(|t| t.span()),
            label_id: a.label().and_then(|t| t.id()),
            id: Some(a.syntax().id()),
            ..CallArg::labelled(label, a.value(), a.syntax().span())
        }
    }
    /// An argument written without a label: `x` of `f(x)`.
    pub(crate) fn plain(x: &next::Expr) -> CallArg {
        CallArg::labelled(None, Some(x.clone()), x.syntax().span())
    }
    /// An argument a form gives with `label`, its value `None` when it is punned (`by:`) or,
    /// unlabelled, missing.
    pub(crate) fn labelled(label: Option<String>, value: Option<next::Expr>, at: Span) -> CallArg {
        let value = match (value, &label) {
            (Some(x), _) => ArgValue::Written(x),
            (None, Some(_)) => ArgValue::Punned,
            (None, None) => ArgValue::Missing,
        };
        CallArg {
            label,
            value,
            mutable: false,
            at,
            label_at: None,
            label_id: None,
            id: None,
        }
    }
    /// An argument checked already, which the callee coerces as it does any other.
    pub(crate) fn held(label: Option<String>, v: TExpr, at: Span) -> CallArg {
        CallArg {
            label,
            value: ArgValue::Checked(Box::new(v)),
            mutable: false,
            at,
            label_at: None,
            label_id: None,
            id: None,
        }
    }
    /// Where its value is written: the value, else the whole argument.
    pub(crate) fn value_at(&self) -> Span {
        self.written().map_or(self.at, |x| x.syntax().span())
    }
    /// Its expression, when it was written: what a test of an argument's shape reads.
    pub(crate) fn written(&self) -> Option<&next::Expr> {
        match &self.value {
            ArgValue::Written(x) => Some(x),
            ArgValue::Checked(_) | ArgValue::Punned | ArgValue::Missing => None,
        }
    }
}

/// Statements evaluating the keys, and the loan that consumes them.
pub(super) type CellArg = (Vec<TStmt>, Lend);

impl Infer<'_> {
    /// Can this read wait until after setup for the following operands?
    /// A pure read of a mutable plain value still has to run in order:
    /// a later operand may replace it. Heap places pass by loan or move.
    pub(super) fn can_defer_read(&self, value: &TExpr) -> bool {
        if !super::super::expr::pure(value) {
            return false;
        }
        let TK::Var(v) = value.field_root().kind else {
            return true;
        };
        self.row(v).fixed
            || !self
                .zonk(&value.ty)
                .copied(&cpl_items::fields::fields(self.items))
    }

    /// Run the written arguments in order before opening the loans. Preserve
    /// key names after the last effect so R10 can still use facts like i != j.
    pub(super) fn stage_arguments(
        &mut self,
        typed: &mut [Option<TArg>],
        lent: &mut [Option<CellArg>],
        lent_roots: &BTreeSet<VarRef>,
        pre: &mut Vec<TStmt>,
    ) {
        let last_effect = typed
            .iter()
            .zip(lent.iter())
            .rposition(|(arg, loan)| match loan {
                Some((keys, _)) => !keys.is_empty(),
                None => matches!(arg, Some(TArg::Value(_, e)) if !super::super::expr::pure(e)),
            });
        for (k, t) in typed.iter_mut().enumerate() {
            if let Some((keys, loan)) = &mut lent[k] {
                pre.append(keys);
                if last_effect.is_some_and(|last| k < last) {
                    if self.is_lender(&loan.root) {
                        self.save_lender_args(&mut loan.root, pre);
                    }
                    self.save_keys(&mut loan.keys, pre);
                }
                continue;
            }
            // A built struct's parts are read one by one, so a name in it (a variadic
            // pack's) stays the name the struct reads where it is made, not a value moved
            // into a temp.
            let Some(TArg::Value(_, v)) = t else { continue };
            // A read of what the call lends a cell of is read inside the lend, where
            // ownership sees the two together (R10).
            let mut used = BTreeSet::new();
            super::super::free::free_vars(v, false, &mut used, &mut BTreeSet::new());
            if !used.is_disjoint(lent_roots) {
                continue;
            }
            let mut parts = vec![v];
            while let Some(v) = parts.pop() {
                if self.can_defer_read(v) {
                    continue;
                }
                let v = match v {
                    TExpr {
                        kind: TK::Struct(fs),
                        ..
                    } => {
                        parts.extend(fs.iter_mut().rev());
                        continue;
                    }
                    v => v,
                };
                pre.push(self.hold_in_place("$arg", v));
            }
        }
    }

    /// Map each parameter to its written argument, leaving defaults empty.
    pub(super) fn argument_slots(
        &mut self,
        args: &[CallArg],
        formals: &[Formal<'_>],
        span: Span,
    ) -> (Vec<Option<usize>>, Option<Cause>) {
        let mut misbound: Option<Cause> = None;
        let mut slot: Vec<Option<usize>> = vec![None; formals.len()];
        let (mut next, mut excess) = (0, false);
        for (k, a) in args.iter().enumerate() {
            let at = match &a.label {
                None => {
                    while next < formals.len() && formals[next].named_only {
                        next += 1;
                    }
                    next += 1;
                    excess |= next > formals.len();
                    (next <= formals.len()).then(|| next - 1)
                }
                Some(n) => {
                    let at = formals.iter().position(|f| f.label == n);
                    if at.is_none() {
                        misbound.get_or_insert(self.fail(
                            a.value_at(),
                            Msg::verdict(
                                cpl_diag::codes::UNKNOWN_ARG_NAME,
                                format!("no parameter named `{n}`"),
                            ),
                        ));
                    }
                    at
                }
            };
            match at {
                Some(i) if slot[i].is_none() => slot[i] = Some(k),
                Some(i) => {
                    misbound.get_or_insert(self.fail(
                        a.value_at(),
                        Msg::verdict(
                            cpl_diag::codes::WRONG_ARG_COUNT,
                            format!("`{}` is given twice", formals[i].label),
                        ),
                    ));
                }
                None => {}
            }
        }
        let missing = (0..formals.len()).any(|i| slot[i].is_none() && formals[i].default.is_none());
        if excess || (missing && args.iter().all(|a| a.label.is_none())) {
            let msg = super::super::formal::count_msg(formals, &slot, args);
            misbound.get_or_insert(self.fail(span, msg));
        } else if missing {
            for (i, f) in formals.iter().enumerate() {
                if slot[i].is_none() && f.default.is_none() {
                    misbound.get_or_insert(self.fail(
                        span,
                        Msg::verdict(
                            cpl_diag::codes::WRONG_ARG_COUNT,
                            format!("no argument for `{}`", f.label),
                        ),
                    ));
                }
            }
        }
        // Arguments that do not fit the parameters make the call the error: its bounds are not asked.
        if misbound.is_some() {
            let at = self.b.item.at(span);
            self.b.close.obligations.retain(|o| o.2 != at);
        }
        (slot, misbound)
    }
}
