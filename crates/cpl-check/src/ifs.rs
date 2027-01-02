//! `if` chains, as expressions and as statements: the type their branches meet in.

use super::*;

impl Infer<'_> {
    /// `if c: a elif d: b else: e`: with no expected type, the branches meet in a type of their
    /// own: the `else`'s, or, when it is a bare `None`, that of the first branch giving a
    /// value. The rest are checked against it.
    pub(super) fn if_chain(
        &mut self,
        branches: Vec<(next::Condition, next::ArmBody)>,
        otherwise: Option<next::ArmBody>,
        want: Option<Want<'_>>,
        span: Span,
    ) -> TExpr {
        let mk = |kind, ty| TExpr { kind, ty, span };
        let valued = otherwise.is_some();
        // An open type wanted, a type parameter's to infer, takes the type the branches join to,
        // so an entry branch reads as its sibling's value (decision 810); a lambda's result
        // still takes its first branch's, so `n => if c: print(n) else: debug(n)` is `()`.
        let open = want.is_some_and(|w| {
            matches!(self.shallow_ref(w.ty), Ty::Var(v) if !self.b.solver.tys.foreign(*v)
                && self.b.solver.tys[*v].origin.kind != super::nest::VarKind::Lambda)
        });
        let was = self.b.mode;
        let joining = self.join_mode(want.is_none() && valued);
        let want = want.filter(|_| !open);
        let (ty, mut from, arms, else_) = self.with_mode(joining, |cx| {
            cx.chain_type(&branches, &otherwise, want, was)
        });
        let checked = else_.is_some();
        let else_ = match (else_, &otherwise) {
            (Some(e), _) => e,
            (None, Some(o)) => self.arm_body(o, arm_want(ty.as_ref(), from, want, true)),
            (None, None) => mk(TK::Unit, Ty::Unit),
        };
        let ty = match ty {
            _ if !valued => Ty::Unit,
            Some(t) => t,
            None => {
                from = Some(else_.span);
                self.join_ty(&else_.ty.clone())
            }
        };
        let converts = valued && self.shallow(&ty) != Ty::Unit;
        let why = branch_why(from, want).filter(|_| converts);
        let else_leaves = otherwise
            .as_ref()
            .is_some_and(|o| o.leaves(&|n| self.traps(n)));
        let mut tail = match why.filter(|_| !else_leaves && !checked) {
            Some(why) => self.coerce(else_, &ty, why),
            None => else_,
        };
        let mut result = if from.is_some() && !else_leaves && tail.ty.is_error() {
            &tail.ty
        } else {
            &ty
        }
        .clone();
        for (c, b, leaves) in arms.into_iter().flatten().rev() {
            // A branch that leaves gives no value to convert.
            let joining = from.is_some() && !leaves && !b.ty.is_error();
            let b = match why.filter(|_| !leaves) {
                Some(why) => self.coerce(b, &ty, why),
                None => b,
            };
            // A failed join has no inferred result. Don't try the enclosing
            // operator or bound on just the `else` type. A type imposed by
            // the context, in contrast, is known independently of the arms.
            if joining && b.ty.is_error() {
                result = b.ty.clone();
            }
            tail = mk(
                TK::If(Box::new(c), Box::new(b), Box::new(tail)),
                result.clone(),
            );
        }
        tail
    }
    /// An `if` chain's type and the arms that gave it, checked joining when no type is wanted:
    /// the `else`'s, checked under `was`, or the first branch giving a value.
    #[allow(clippy::type_complexity)]
    fn chain_type(
        &mut self,
        branches: &[(next::Condition, next::ArmBody)],
        otherwise: &Option<next::ArmBody>,
        want: Option<Want<'_>>,
        was: Mode,
    ) -> (
        Option<Ty>,
        Option<Span>,
        Vec<Option<(TExpr, TExpr, bool)>>,
        Option<TExpr>,
    ) {
        let valued = otherwise.is_some();
        let mut ty = want.filter(|_| valued).map(|w| w.ty.clone());
        // The branch whose value gave the chain its type, when no expected type did.
        let mut from = None;
        let mut arms: Vec<Option<(TExpr, TExpr, bool)>> = branches.iter().map(|_| None).collect();
        let mut else_ = None;
        if let (Some(o), None) = (&otherwise, &ty) {
            let none = |n: &next::NameRef| self.names_none(n);
            let leaves = |b: &next::ArmBody| b.leaves(&|n| self.traps(n));
            // An `else:` giving `None`, or leaving, gives no type: the first branch that does gives it.
            let gn = gives_none(o, &none);
            if gn || leaves(o) && branches.iter().any(|(_, b)| !leaves(b)) {
                let first = (branches.iter())
                    .position(|(_, b)| !leaves(b) && !(gn && gives_none(b, &none)));
                if let Some(i) = first {
                    let arm = self.if_arm(&branches[i], None);
                    ty = Some(self.join_ty(&arm.1.ty.clone()));
                    from = Some(arm.1.span);
                    arms[i] = Some(arm);
                }
            } else {
                let e = self.with_mode(was, |cx| cx.arm_body(o, None));
                let mut t = self.join_ty(&e.ty.clone());
                let mut why = Why::Checked;
                from = Some(e.span);
                // An `Int` `else` converts to a sibling's `Mod<P>`, as the sibling would to an
                // `else`'s (R02.10.1, R04.4.28): the branches are checked first for one.
                if self.shallow(&t) == Ty::Int {
                    if let Some((at, to)) = self.int_sibling(branches, &mut arms) {
                        (t, why, from) = (to, Why::Branch(at), Some(at));
                    }
                } else if self.reads_by_coerce(&t) {
                    // An entry `else` reads as a sibling's value type: `if c: n else: st.last!`
                    // is an `Int` (decision 808).
                    if let Some((at, to)) = self.read_sibling(branches, &mut arms, &t) {
                        (t, why, from) = (to, Why::Branch(at), Some(at));
                    }
                }
                let e = match !o.leaves(&|n| self.traps(n)) && self.shallow(&t) != Ty::Unit {
                    true => self.coerce(e, &t, why),
                    false => e,
                };
                ty = Some(t);
                else_ = Some(e);
            }
        }
        for (arm, br) in arms.iter_mut().zip(branches) {
            if arm.is_none() {
                // A branch of an `if` that gives no value is statements, its last `if` too.
                *arm = Some(self.if_arm(br, arm_want(ty.as_ref(), from, want, valued)));
            }
        }
        (ty, from, arms, else_)
    }
    /// The first branch giving a type the `else`'s `have` reads as, its arms checked with no
    /// type wanted: its span and type.
    #[allow(clippy::type_complexity)]
    fn read_sibling(
        &mut self,
        branches: &[(next::Condition, next::ArmBody)],
        arms: &mut [Option<(TExpr, TExpr, bool)>],
        have: &Ty,
    ) -> Option<(Span, Ty)> {
        for (i, br) in branches.iter().enumerate() {
            let arm = self.if_arm(br, None);
            let t = self.zonk(&arm.1.ty);
            let hit = !arm.2 && t != self.zonk(have) && self.reads_over(have, &t);
            let at = arm.1.span;
            arms[i] = Some(arm);
            if hit {
                return Some((at, t));
            }
        }
        None
    }
    /// The first branch giving a struct an `Int` converts to, its arms checked with no type
    /// wanted: its span and type.
    #[allow(clippy::type_complexity)]
    fn int_sibling(
        &mut self,
        branches: &[(next::Condition, next::ArmBody)],
        arms: &mut [Option<(TExpr, TExpr, bool)>],
    ) -> Option<(Span, Ty)> {
        for (i, br) in branches.iter().enumerate() {
            let arm = self.if_arm(br, None);
            let t = self.shallow(&arm.1.ty);
            let hit =
                !arm.2 && super::variants::int_conversion(self.rows, self.impls(), &t).is_some();
            let at = arm.1.span;
            arms[i] = Some(arm);
            if hit {
                return Some((at, t));
            }
        }
        None
    }
    fn if_arm(
        &mut self,
        (c, b): &(next::Condition, next::ArmBody),
        want: Option<Want<'_>>,
    ) -> (TExpr, TExpr, bool) {
        let parts: Vec<next::CondPart> = c.parts().collect();
        let narrows = matches!(&parts[..], [next::CondPart::Bound(_)]);
        let c = self.cond(c);
        // The branch a bound test guards sees the bound (R08.2.9), so the bounds it obliges are
        // met inside it, and those from before it outside it.
        if narrows {
            self.solve();
        }
        let n = self.b.close.assumed.len();
        if let TK::HasBound(t, r) = &c.kind {
            if let Ty::Param(i) = self.shallow(t) {
                self.b.close.assumed.push((i, r.clone()));
            }
        }
        let keys = self.b.env.distinct_keys.len();
        if let TK::Cmp(CmpOp::Ne, a, b) = &c.kind {
            if let (TK::Var(x), TK::Var(y)) = (&a.kind, &b.kind) {
                if self.row(*x).fixed && self.row(*y).fixed {
                    self.b.env.distinct_keys.push((*x, *y));
                }
            }
        }
        // A bound test that failed to check is the error: the branch it narrows is downstream of it.
        let b2 = match narrows && self.is_error(&c.ty) {
            true => Self::error_said(c.span, self.error_of(&c.ty, c.span)),
            false => self.arm_body(b, want),
        };
        if narrows {
            self.solve();
        }
        self.b.env.distinct_keys.truncate(keys);
        self.b.close.assumed.truncate(n);
        self.close_scope(Span::new(c.span.start, b2.span.end));
        (c, b2, b.leaves(&|n| self.traps(n)))
    }
    /// The error an `if const` test gives when it is not a `Bool` known at compile time
    /// (R08.2.9). A known test checks as an ordinary `if`'s, both branches included.
    fn unconst_test(&mut self, c: Option<next::Condition>, span: Span) -> Option<Cause> {
        let parts: Vec<next::CondPart> = c.iter().flat_map(|c| c.parts()).collect();
        let at = c.as_ref().map_or(span, |c| self.at(c));
        if let [next::CondPart::Expr(e)] = parts.as_slice() {
            if let Some(Some(Scalar::Bool(_))) = self.const_value(e) {
                return None;
            }
        }
        let text = cpl_diag::msgs::ir::BAD_NUMBER_THE_TEST_OF_AN.say(&[]);
        Some(self.fail(at, Msg::verdict(cpl_diag::codes::BAD_NUMBER, text)))
    }
    /// A condition whose body is missing still checks, so its names resolve (editor/recovery.md).
    fn bodiless(&mut self, c: &next::Condition) {
        let c = self.cond(c);
        self.close_scope(c.span);
    }
    pub(super) fn if_expr(
        &mut self,
        i: &next::IfExpr,
        want: Option<Want<'_>>,
        span: Span,
    ) -> TExpr {
        if let Some(said) = i
            .is_const()
            .then(|| self.unconst_test(i.cond(), span))
            .flatten()
        {
            return Self::error_said(span, said);
        }
        let mut branches: Vec<(next::Condition, next::ArmBody)> = Vec::new();
        match (i.cond(), i.body()) {
            (Some(c), Some(b)) => branches.push((c, b)),
            (Some(c), None) => self.bodiless(&c),
            (None, _) => {}
        }
        for e in i.elifs() {
            match (e.cond(), e.body()) {
                (Some(c), Some(b)) => branches.push((c, b)),
                (Some(c), None) => self.bodiless(&c),
                (None, _) => {}
            }
        }
        let otherwise = i.else_clause().and_then(|e| e.body());
        self.if_chain(branches, otherwise, want, span)
    }
    /// `if` written as a statement: its blocks give a value only against `want`, as the last
    /// line of a block with an `else`.
    pub(super) fn if_stmt(&mut self, i: &next::IfStmt, want: Option<Want<'_>>) -> TExpr {
        let span = self.at(i);
        if let Some(said) = i
            .is_const()
            .then(|| self.unconst_test(i.cond(), span))
            .flatten()
        {
            return Self::error_said(span, said);
        }
        let mut branches: Vec<(next::Condition, next::ArmBody)> = Vec::new();
        match (i.cond(), i.body()) {
            (Some(c), Some(b)) => branches.push((c, next::ArmBody::Block(b))),
            (Some(c), None) => self.bodiless(&c),
            (None, _) => {}
        }
        for e in i.elifs() {
            match (e.cond(), e.body()) {
                (Some(c), Some(b)) => branches.push((c, b)),
                (Some(c), None) => self.bodiless(&c),
                (None, _) => {}
            }
        }
        let otherwise = i.else_clause().and_then(|e| e.body());
        self.if_chain(branches, otherwise, want, span)
    }
}

/// A branch whose value is a bare `None`, as `is_none` resolves a name.
fn gives_none(b: &next::ArmBody, is_none: &dyn Fn(&next::NameRef) -> bool) -> bool {
    let none = |e: &next::Expr| matches!(super::index::unparen(e.clone()), next::Expr::Name(n) if is_none(&n));
    let stmt =
        |s: &next::Stmt| matches!(s, next::Stmt::Expr(x) if x.expr().is_some_and(|e| none(&e)));
    match b {
        next::ArmBody::Expr(e) => none(e),
        next::ArmBody::Stmt(s) => stmt(s),
        next::ArmBody::Block(b) => {
            matches!(b.entries().last(), Some(next::BlockEntry::Stmt(s)) if stmt(&s))
        }
    }
}

/// What a branch is checked for: the branch that gave the chain its type, else what wanted it.
fn branch_why(from: Option<Span>, want: Option<Want<'_>>) -> Option<Why> {
    from.map(Why::Branch).or(want.map(|w| w.why))
}

/// What a branch is checked against: `ty`, for `branch_why`; with no `else`, the branches are
/// statements.
fn arm_want<'a>(
    ty: Option<&'a Ty>,
    from: Option<Span>,
    want: Option<Want<'_>>,
    valued: bool,
) -> Option<Want<'a>> {
    match (ty, branch_why(from, want)) {
        (Some(t), Some(why)) => Some(Want::new(t, why)),
        (None, _) | (Some(_), None) => (!valued).then_some(Want::UNIT),
    }
}
