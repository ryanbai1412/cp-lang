//! Postfix `x?` and its extent (R02.4.7): an `x?` reads `x`'s value, and when `x` is `None`
//! the nearest enclosing extent is `None`. `?` is never control flow. Postfix `x!` unwraps:
//! a `?T`'s payload, or a whole sequence of `?T` through `@operator("!")` (R02.4.8).
use super::*;
use cpl_base::unbuilt::Unbuilt;

/// Evaluate each operand in the success arm of all earlier tests.
pub(super) struct Extent {
    depth: usize,
    tests: Vec<Test>,
}

struct Test {
    binding: Option<TStmt>,
    read: TExpr,
}

impl Infer<'_> {
    /// Whether a `T` beside the `?T` `r` lifts into it, so `?T`'s operator impl takes both
    /// (R02.4.4): `1 + d` with `d: ?Int`.
    pub(super) fn lifts_beside(&self, op: BinOp, l: &Ty, r: &Ty) -> bool {
        let Some(inner) = self.optional_of(r) else {
            return false;
        };
        if self.declares_operators(l) && self.zonk(l) != self.zonk(&inner) {
            return false;
        }
        self.op_trait_of(op.spelling(), true)
            .is_some_and(|tr| self.has_impl(self.shallow_ref(r), tr))
    }

    /// Whether a call of `fd` wanting the `?T` `want` lets its arguments fix the result's type
    /// parameter, the `T` lifting after the call (R02.4.4): `min(r, p - r)` as a `?Int` is
    /// `min<Int>`, as `?T` has no order.
    pub(super) fn lifts_after(&self, want: &Ty, fd: &cpl_items::decls::FnDecl) -> bool {
        let fixed = |i: &usize| (fd.params.iter()).any(|p| super::unify::mentions(&p.ty, *i));
        self.optional_of(want).is_some() && matches!(&fd.ret, Ty::Param(i) if fixed(i))
    }

    /// `a op b` ordering an optional, which does not lift: `None` is neither small nor large
    /// (R02.4.5). The error node, or `None` when neither side is optional or `op` is `==`/`!=`.
    pub(super) fn unlifted_order(
        &mut self,
        op: CmpOp,
        a: &TExpr,
        b: &TExpr,
        span: Span,
    ) -> Option<TExpr> {
        if matches!(op, CmpOp::Eq | CmpOp::Ne) {
            return None;
        }
        // A plain value beside an optional was lifted to one (R02.4.4): only the written
        // optional is the reader's to settle.
        let lifted = |e: &TExpr| matches!(&e.kind, TK::Struct(v) if matches!(v.first(), Some(TExpr { kind: TK::Bool(true), .. })));
        let mut sides =
            ([a, b].into_iter()).filter(|e| self.optional_of(&e.ty).is_some() && !lifted(e));
        let (first, both) = (sides.next(), sides.next().is_some());
        let any = [a, b]
            .into_iter()
            .find(|e| self.optional_of(&e.ty).is_some())?;
        let side = first.unwrap_or(any);
        let (t, what) = (self.show(&side.ty), "an optional");
        let text = cpl_diag::msgs::check::OPTIONAL_COMPARE_IS_OPTIONAL_VALUES_CAN;
        let text = text.say(&[&t, &what, &op]);
        let mut msg = Msg::verdict(cpl_diag::codes::OPTIONAL_COMPARE, text);
        let mut at = span;
        if first.is_some() && !both {
            self.none_ordered(side, &op, &mut msg);
            at = side.span;
        }
        let said = self.fail(at, msg);
        Some(TExpr {
            kind: TK::Error,
            ty: Ty::Error(said),
            span,
        })
    }

    /// `e` as an extent wanting `want`: an optional, `None` when any `?` in it found `None`.
    pub(super) fn extent(&mut self, e: &next::Expr, want: Option<&Ty>) -> TExpr {
        let inner = want.map(|w| self.optional_of(w).unwrap_or_else(|| w.clone()));
        let depth = self.b.env.scopes.len();
        self.b.env.tries.push(Extent {
            depth,
            tests: Vec::new(),
        });
        let v = self.expr(e, inner.as_ref());
        let tests = self.b.env.tries.pop().map(|x| x.tests).unwrap_or_default();
        if tests.is_empty() || self.shallow(&v.ty).is_error() {
            return v;
        }
        let span = v.span;
        let mk = |kind, ty| TExpr { kind, ty, span };
        let (opt, value) = match self.optional_of(&v.ty) {
            Some(_) => (v.ty.clone(), v),
            None => {
                let opt = self.optional_ty(v.ty.clone(), span);
                (opt.clone(), self.some(v, opt))
            }
        };
        let inner = self
            .optional_of(&opt)
            .unwrap_or_else(|| Ty::Error(self.unsaid(span)));
        let none = vec![mk(TK::Bool(false), Ty::Bool), mk(TK::Unset, inner)];
        tests
            .into_iter()
            .rev()
            .fold(value, |acc, Test { binding, read }| {
                let has = mk(TK::Field(Box::new(read), 0), Ty::Bool);
                let no = mk(TK::Struct(none.clone()), opt.clone());
                let pick = mk(
                    TK::If(Box::new(has), Box::new(acc), Box::new(no)),
                    opt.clone(),
                );
                super::expr::block(binding.into_iter().collect(), pick)
            })
    }

    /// `x?` inside an extent: `x`'s value, held so the extent can test it first.
    pub(super) fn question(&mut self, x: &next::Expr, span: Span) -> TExpr {
        let open = self.b.env.tries.last().map(|t| t.depth);
        if open != Some(self.b.env.scopes.len()) {
            // A `?` with no extent of its own around it, or under a name the extent can't see.
            let kind = "Try".to_string();
            let said = self.fail(span, Unbuilt::Expression { kind });
            return Self::error_said(span, said);
        }
        let v = self.expr(x, None);
        let Some(inner) = self.optional_of(&v.ty) else {
            let mut cause = self.error_of(&v.ty, span);
            if !self.shallow(&v.ty).is_error() {
                let t = self.show(&v.ty);
                let text = cpl_diag::msgs::ir::TYPE_MISMATCH_NEEDS_AN_OPTIONAL_FOUND.say(&[&t]);
                cause = self.fail(span, Msg::verdict(cpl_diag::codes::TYPE_MISMATCH, text));
            }
            return Self::error_said(span, cause);
        };
        let mut read = v;
        // A later operand can replace a mutable binding between its tag
        // and payload reads. A fixed field path stays valid across both.
        let fixed = matches!(read.field_root().kind, TK::Var(v) if self.row(v).fixed);
        let binding = (!fixed).then(|| {
            self.b.env.scopes.push(HashMap::new());
            let held = self.hold_in_place("$q", &mut read);
            self.b.env.scopes.pop();
            held
        });
        read.span = span;
        if let Some(open) = self.b.env.tries.last_mut() {
            open.tests.push(Test {
                binding,
                read: read.clone(),
            });
        }
        TExpr {
            kind: TK::Field(Box::new(read), 1),
            ty: inner,
            span,
        }
    }

    /// A `?` a condition tests directly gives it no value (R02.4.7).
    pub(super) fn question_in_cond(&mut self, e: &next::Expr) -> Option<Cause> {
        let at = e.bare_try()?;
        let span = self.at(e);
        let text = cpl_diag::msgs::check::CANNOT_USED_DIRECTLY_CONDITION.say(&[]);
        let mut msg = Msg::verdict(cpl_diag::codes::QUESTION_IN_CONDITION, text);
        msg.fixes.push(cpl_base::msg::Fix::new(
            "treat `None` as false",
            vec![(
                self.b.item.at(span),
                format!("({}) ?? false", self.text(span)),
            )],
        ));
        Some(self.fail(at, msg))
    }

    /// A discarded expression drops propagation even when the `?` is inside
    /// a call or an index. A fallback consumes it first (R02.4.7).
    pub(super) fn dropped_question(&mut self, e: &next::Expr) -> bool {
        let Some(span) = e.bare_try() else {
            return false;
        };
        let q = self.text(span).to_string();
        let text = cpl_diag::msgs::check::DROPPED_QUESTION_THE_RESULT_OF_IS.say(&[&q]);
        self.err(span, Msg::verdict(cpl_diag::codes::DROPPED_QUESTION, text));
        true
    }
    /// The right side of `l ?? rhs` over a payload of type `inner`, and the type the `??` gives.
    /// A range payload is read as an `Int` (R03.1.7): a fallback that may lie outside the range
    /// makes the `??` an `Int`, and one known inside keeps the range.
    pub(super) fn fallback(&mut self, rhs: &next::Expr, inner: Ty) -> (TExpr, Ty) {
        // A payload that reads as another type meets a fallback of that type through it:
        // `a.max() ?? 0` (R06.4.12).
        if self.reads_by_coerce(&inner) {
            let r = self.expr(rhs, None);
            let rt = self.zonk(&r.ty);
            let to = self.optional_of(&rt).is_none()
                && super::reads::reads_across(&self.shallow(&inner), &rt);
            return (r, if to { rt } else { inner });
        }
        if !self.shallow(&inner).is_int_range() {
            return (self.expr(rhs, Some(&inner)), inner);
        }
        let r = self.expr(rhs, Some(&Ty::Int));
        let held = self.optional_of(&r.ty).is_some() || self.held_in(&r, &inner);
        (r, if held { inner } else { Ty::Int })
    }
    /// Whether `r` lies in the range type `t`: it has that type, or its value is known inside
    /// `t`'s ends.
    fn held_in(&self, r: &TExpr, t: &Ty) -> bool {
        let (t, rt) = (self.shallow(t), self.shallow(&r.ty));
        if rt == t {
            return true;
        }
        let Ty::Range(lo, hi) = t else { return false };
        let known = unify::known_range(&self.b.env.let_ranges, &|v| self.var_ty(v), r);
        let typed = if let Ty::Range(a, b) = rt {
            Some((a, b))
        } else {
            None
        };
        known.or(typed).is_some_and(|(i, j)| lo <= i && j <= hi)
    }
}

impl<'a> Infer<'a> {
    /// `x!`: the value, checked present.
    pub(super) fn unwrap_expr(
        &mut self,
        u: &next::UnwrapExpr,
        _want: Option<&Ty>,
        span: Span,
    ) -> TExpr {
        let mk = |kind, ty| TExpr { kind, ty, span };
        let Some(x) = u.inner() else {
            return self.unread(span);
        };
        let v = self.expr(&x, None);
        let Some(inner) = self.optional_of(&v.ty) else {
            if let Some(m) = self.unwrap_method(&v.ty) {
                return self.method_call(v, &m, vec![], span, false);
            }
            let clash = self.clash_in(&v.ty);
            let ty = self.show(&v.ty);
            let cause = self.report(span, Unbuilt::Unwrap { ty }, clash);
            return mk(TK::Error, Ty::Error(cause));
        };
        // On a place this is the payload place itself (decision 776).
        mk(TK::Unwrapped(Box::new(v)), inner)
    }
    /// `xs!` on a struct with an impl of the `@operator("!")` trait: the name of its fn, as
    /// `[D]?T` and `List<?T>` unwrap every element (R02.4.8).
    pub(super) fn unwrap_method(&self, t: &Ty) -> Option<String> {
        let rt = self.recv_ty(t);
        if !matches!(rt, Ty::Struct(..)) {
            return None;
        }
        let traits = self.rows.operator_traits(self.syms.get("!")?);
        let (n, _) = (traits.into_iter())
            .filter_map(|tr| self.rows.operator_method(tr))
            .find(|&(n, _)| self.impls().lookup_member(&rt, n).is_some())?;
        Some(self.syms.text(n).to_string())
    }
}
