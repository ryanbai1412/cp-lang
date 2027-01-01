//! Operators and fn items as values at a bound (R08.1.9): a bare operator is its `@operator`
//! trait's fn item, and an item passed where a struct with a `@from_op` fn is wanted, or at a
//! bound the item has no impl of but such a struct has, is that fn's call on the item.
use super::*;

impl Infer<'_> {
    pub(super) fn operator_item(&self, field: &Ty) -> bool {
        let Ty::Clo(c) = self.shallow_ref(field) else {
            return false;
        };
        let CloRef::Item(item) = &**c else {
            return false;
        };
        let f = self.items.f(item.decl);
        matches!(f.owner, Some(decls::Owner::Trait(tr)) if self.rows.is_operator_trait(tr))
            || cpl_diag::habits::fold_operator(&f.item.module, &f.name)
    }
    /// The signature of a closure, in the caller's terms.
    pub(super) fn clo_sig(&mut self, c: &CloRef) -> (Vec<Ty>, Ty) {
        match c {
            CloRef::Item(f) => {
                let fd = self.items.f(f.decl);
                let sub = Subst {
                    tys: &f.targs,
                    sets: &f.sets,
                };
                // A method's item is the fn of its receiver and its parameters, as a bare
                // operator's is (`ap(+)(2, 3)`).
                let recv = (fd.self_ty.as_ref())
                    .filter(|_| fd.self_mode != SelfMode::None)
                    .map(|t| match fd.self_mode {
                        SelfMode::Mut => Ty::Mut(Box::new(sub.ty(t))),
                        SelfMode::Value | SelfMode::None => sub.ty(t),
                    });
                let ps = recv
                    .into_iter()
                    .chain(fd.params.iter().map(|p| match p.mutable {
                        true => Ty::Mut(Box::new(sub.ty(&p.ty))),
                        false => sub.ty(&p.ty),
                    }))
                    .collect();
                let r = self.ret_ty(f);
                (ps, r)
            }
            CloRef::Lambda(id, tys, sets) => {
                let info = &self.sticky.lambdas[id];
                if info.generic.is_none() {
                    return (info.params.clone(), info.ret.clone());
                }
                let sub = Subst { tys, sets };
                (
                    info.params.iter().map(|t| sub.ty(t)).collect(),
                    sub.ty(&info.ret),
                )
            }
        }
    }
    /// A bare operator (`+`) wanted as a value of an open type, or of a struct with a `@from_op`
    /// fn: its trait's fn item, which keeps its identity in its type (decision 592), so a walk
    /// of `each(+, max)`'s fields still meets `FromOp`. Wanted as a fn, or at a bound only a fn
    /// type meets, it is the lambda it is written as.
    pub(super) fn op_item(&mut self, op: BinOp, want: Option<&Ty>, span: Span) -> Option<TExpr> {
        let m = (self.syms.get(&op.to_string())).and_then(|op| self.rows.binary_operator(op))?;
        let f = self.fnref(m, Vec::new(), Vec::new(), span);
        let item = Ty::Clo(Box::new(CloRef::Item(f.clone())));
        let open = match want.map(|w| self.shallow(w)) {
            // Where a bound is met by a fn type and neither the operator's own item
            // (`impl Op for type_of(+)`) nor a `@from_op` fn the operator meets the bounds of
            // (`Monoid.of(-)` is not one), the operator is the fn it is written as, typed by
            // that impl as a lambda is (R08.1.9).
            Some(Ty::Var(v)) => {
                !self.obliged(v)
                    || (self
                        .bounds_on(v)
                        .iter()
                        .any(|tr| self.impls().has_impl(&item, *tr))
                        || self.op_bound_fn(v, &item).is_some()
                        || self.fn_impl(v, 2).is_none())
            }
            Some(Ty::Struct(s, ..)) => self.op_struct_fn(s).is_some(),
            _ => false,
        };
        if !open {
            return None;
        }
        Some(TExpr {
            kind: TK::FnItem(f.clone()),
            ty: Ty::Clo(Box::new(CloRef::Item(f))),
            span,
        })
    }
    /// The body of trait fn `m` with none of its own: the call of `Self`'s impl of it.
    pub(super) fn trait_dispatch(&mut self, m: FnId, tr: TraitId, params: &[LocalId]) -> TExpr {
        let span = Span::new(0, 0);
        let var = |l, ty| TExpr {
            kind: TK::Var(VarRef::Local(l)),
            ty,
            span,
        };
        let fd = self.items.f(m);
        let recv = (self.b.env.self_local).map(|l| Box::new(TArg::Value(var(l, Ty::Param(0)))));
        let args = (params.iter().zip(&fd.params))
            .map(|(&l, p)| TArg::Value(var(l, p.ty.clone())))
            .collect();
        let n = self.items.t(tr).defaults.len();
        TExpr {
            kind: TK::CallTrait {
                ctx: self.trait_ctx(tr, &fd.name),
                tr: decls::TraitRef {
                    tr,
                    args: (1..=n).map(Ty::Param).collect(),
                },
                method: Sym::of(&fd.name),
                self_ty: Box::new(Ty::Param(0)),
                targs: (n + 1..fd.generics.len()).map(Ty::Param).collect(),
                sets: Box::default(),
                recv,
                args,
            },
            ty: self.b.env.ret.0.clone(),
            span,
        }
    }
    fn op_struct_fn(&self, s: StructId) -> Option<FnId> {
        self.marks.marked_from_op(s).first().copied()
    }
    /// Whether some impl of `tr` is for `t`'s own type.
    pub(super) fn has_impl(&self, t: &Ty, tr: TraitId) -> bool {
        (self.impls().impls_fitting(tr, t))
            .any(|im| !im.blanket() && self.impls().fits_impl(im, t).is_some())
    }
    /// The traits open type `v` is bound by so far.
    fn bounds_on(&self, v: usize) -> Vec<TraitId> {
        (self.b.close.obligations.iter())
            .filter(|(t, ..)| self.shallow(t) == Ty::Var(v))
            .map(|(_, r, ..)| r.tr)
            .collect()
    }
    /// The `@from_op` fn whose struct has an impl of a bound on `v` that `item` has none of, and
    /// whose bounds on its operand `item` meets.
    fn op_bound_fn(&self, v: usize, item: &Ty) -> Option<FnId> {
        let missing: Vec<TraitId> = (self.bounds_on(v).into_iter())
            .filter(|tr| !self.impls().has_impl(item, *tr))
            .collect();
        // The `@from_op` fns of the structs with an impl of a missing bound, in declaration order.
        let mut by = Vec::new();
        for tr in &missing {
            for im in self.impls().impls_of(*tr) {
                if let Ty::Struct(s, ..) = &im.for_ {
                    by.extend_from_slice(self.marks.marked_from_op(*s));
                }
            }
        }
        by.sort_by_key(|&f| self.items.fn_place(f));
        by.dedup();
        by.into_iter().find(|&m| {
            let fd = self.items.f(m);
            let meets = match fd.params.first().map(|p| &p.ty) {
                Some(Ty::Param(i)) => (fd.bounds.iter())
                    .filter(|(j, _)| j == i)
                    .all(|(_, r)| self.has_impl(item, r.tr)),
                _ => false,
            };
            meets
        })
    }
    /// A fn value given for `v` with no impl of a bound on `v` for its own type is the fn type
    /// an impl of one targets, as a lambda written there is (`fn_impl_for`), and coerces to it
    /// (R08.1.10): a fn item, a generator's item (`fn_item_value`) or a closure held in a name.
    fn item_as_fn_impl(&mut self, e: &TExpr, want: &Ty) {
        let (Ty::Var(v), Ty::Clo(c)) = (self.shallow(want), self.shallow(&e.ty)) else {
            return;
        };
        if (self.bounds_on(v).iter()).any(|tr| self.impls().has_impl(&e.ty, *tr)) {
            return;
        }
        let arity = self.clo_sig(&c).0.len();
        self.fn_impl_for(v, arity);
    }
    /// A lift through M: FromOp<T> leaves T to later uses, then to the
    /// body's Int defaults (R08.2.11). Only a unique operand qualifies.
    fn default_operand(&mut self, f: &FnRef) {
        let fd = self.items.f(f.decl);
        let Ty::Param(input) = fd.params[0].ty else {
            return;
        };
        let mut operands = fd.bounds.iter().filter_map(|(i, bound)| {
            let [Ty::Param(k)] = bound.args.as_slice() else {
                return None;
            };
            (*i == input).then_some(*k)
        });
        let Some(k) = operands.next() else { return };
        if operands.all(|other| other == k) {
            self.b.close.default_int.push(f.targs[k].clone());
        }
    }
    /// `e` as the `@from_op` fn's call when `want` asks for one (R08.1.9); otherwise `e`.
    pub(super) fn lift_item(&mut self, e: TExpr, want: &Ty) -> TExpr {
        let m = match (&e.kind, self.shallow(want)) {
            (TK::FnItem(_), Ty::Struct(s, ..)) => self.op_struct_fn(s),
            (TK::FnItem(_), Ty::Var(v)) => self.op_bound_fn(v, &e.ty),
            _ => None,
        };
        let Some(m) = m else {
            self.item_as_fn_impl(&e, want);
            return e;
        };
        let span = e.span;
        let f = self.fnref(m, Vec::new(), Vec::new(), span);
        let ret = self.ret_ty(&f);
        let param = Subst {
            tys: &f.targs,
            sets: &f.sets,
        }
        .ty(&self.items.f(m).params[0].ty);
        self.guide(&ret, want);
        self.oblige(&f, span);
        if self.operator_item(&e.ty) {
            self.default_operand(&f);
        }
        let arg = self.coerce(e, &param, Why::Param(m, 0));
        TExpr {
            kind: TK::Call {
                f,
                recv: None,
                args: vec![TArg::Value(arg)],
            },
            ty: ret,
            span,
        }
    }
}

/// `x in s` with an `Int` needle into range cells: a checked narrowing to them (R04.4.24).
impl Infer<'_> {
    /// The type `s`'s one `in` impl takes for the needle `x`: its range cells when `x` is an
    /// `Int`, else `x`'s own type.
    pub(super) fn needle_ty(&mut self, x: &TExpr, s: &TExpr, tr: TraitId) -> Ty {
        let any = decls::TraitRef {
            tr,
            args: Vec::new(),
        };
        let st = self.zonk(&self.concrete(&s.ty));
        let held = cpl_items::solve::head_impl(&self.impls(), &st, &any).and_then(|(k, targs)| {
            let sub = Subst {
                tys: &targs,
                sets: &[],
            };
            self.impls().imp(k).trait_.args.first().map(|a| sub.ty(a))
        });
        match held {
            Some(t) if t.is_int_range() && self.shallow(&x.ty) == Ty::Int => t,
            Some(_) | None => x.ty.clone(),
        }
    }
    /// `x in s` as `s`'s `in` trait fn `found`, its needle narrowed as `needle_ty` says.
    pub(super) fn contains_call(
        &mut self,
        found: (TraitId, String, FnId),
        x: TExpr,
        s: TExpr,
        span: Span,
    ) -> TExpr {
        let t = self.needle_ty(&x, &s, found.0);
        let x = if t == x.ty {
            x
        } else {
            // An `Int` needle narrows to the set's integer range, checked when it runs.
            self.coerce(x, &t, Why::Checked)
        };
        TExpr {
            ty: Ty::Bool,
            ..self.operator_call(found, s, Some(x), span)
        }
    }
}
