//! A `-> yields T` call made outside a `for` is a value: the call held, walked by each `for` over
//! it, which reruns it from the start (R07.6.2).
use super::call::CallArg;
use super::expr::block;
use super::member::Called;
use super::*;
use cpl_items::decls::Role;

impl Infer<'_> {
    /// `gen(args)` as a value: the `@role(recipe)` struct around a closure whose body walks
    /// the call. Its arguments are evaluated now; a place stays a place, so the value is lent from
    /// what it names as long as it is held.
    pub(super) fn recipe(&mut self, mut pre: Vec<TStmt>, call: TExpr) -> TExpr {
        let span = call.span;
        let Some(gen) = self.role_structs.role_struct(Role::Recipe) else {
            return block(pre, call);
        };
        let (callee, recv, args, elem) = match call.kind {
            TK::Call { f, recv, args } => {
                let Some((false, elem)) = self.items.f(f.decl).region.clone() else {
                    return block(
                        pre,
                        TExpr {
                            kind: TK::Call { f, recv, args },
                            ..call
                        },
                    );
                };
                let elem = self.result_of(&f, &elem);
                (Callee::Fn(f), recv, args, elem)
            }
            TK::CallTrait {
                tr,
                method,
                recv: Some(recv),
                self_ty,
                args,
                ..
            } => {
                let m = self.items.t(tr.tr).methods.get(&method).copied();
                let Some((false, elem)) = m.and_then(|m| self.items.f(m).region.clone()) else {
                    return self.unsaid_node(span);
                };
                let mut tys = vec![*self_ty];
                tys.extend(tr.args.iter().cloned());
                let elem = Subst {
                    tys: &tys,
                    sets: &[],
                }
                .ty(&elem);
                (Callee::Trait(tr, method), Some(recv), args, elem)
            }
            kind => return block(pre, TExpr { kind, ..call }),
        };
        let mut takes = Vec::new();
        let mut hold = |c: &mut Self, arg| c.recipe_arg(arg, span, &mut pre, &mut takes);
        let recv = recv.map(|r| Box::new(hold(self, *r)));
        let args = args.into_iter().map(|a| hold(self, a)).collect();
        self.b.env.scopes.push(HashMap::new());
        let var = self.temp("$item", elem.clone());
        self.b.env.scopes.pop();
        let unit = |kind| TExpr {
            kind,
            ty: Ty::Unit,
            span,
        };
        let item = TExpr {
            kind: TK::Var(var),
            ty: elem.clone(),
            span,
        };
        let walk = TStmt::Region {
            callee,
            recv,
            args,
            var,
            lend: false,
            bound: false,
            body: unit(TK::Block(vec![TStmt::Yield(item)], None)),
        };
        let value = self.recipe_body(gen, elem, takes, vec![walk], span);
        block(pre, value)
    }

    /// A deferred walk with the values saved at its creation.
    pub(super) fn recipe_body(
        &mut self,
        gen: StructId,
        elem: Ty,
        takes: Vec<VarRef>,
        walk: Vec<TStmt>,
        span: Span,
    ) -> TExpr {
        let unit = |kind| TExpr {
            kind,
            ty: Ty::Unit,
            span,
        };
        let id = self.new_lambda(LambdaInfo {
            yields: Some(elem.clone()),
            takes,
            ..LambdaInfo::new(Vec::new(), Ty::Unit, self.b.decl)
        });
        let lambda = TExpr {
            kind: TK::Lambda {
                id,
                params: Vec::new(),
                body: Box::new(unit(TK::Block(walk, None))),
            },
            ty: self.lambda_ty(id),
            span,
        };
        let sets = self.recipe_sets(gen);
        let field = Subst {
            tys: std::slice::from_ref(&elem),
            sets: &sets,
        }
        .ty(&self.items.s(gen).fields[0].1);
        let ty = Ty::Struct(gen, vec![elem], sets);
        let field = self.fresh_sets(&field);
        let run = self.coerce(lambda, &field, Why::Field(gen, 0));
        TExpr {
            kind: TK::Struct(vec![run]),
            ty,
            span,
        }
    }

    /// A generator value's fresh lend sets.
    pub(super) fn recipe_sets(&mut self, gen: StructId) -> Vec<SetTy> {
        (0..self.items.s(gen).n_sets)
            .map(|_| self.new_set())
            .collect()
    }

    /// A free extension with a sequence receiver keeps normal function
    /// resolution, including getters and explicit type arguments.
    pub(super) fn sequence_arg(&mut self, fd: &decls::FnDecl, arg: &CallArg, want: &Ty) -> TExpr {
        if let Some(seq @ next::Expr::Generator(_)) = arg.written() {
            if self.sequence_receiver(fd) {
                return self.fold_source(seq);
            }
        }
        self.arg_expr(arg, Some(want))
    }

    /// A sequence bound admits a lazy walk. A concrete receiver such as
    /// a list can require indexing and still needs the collection.
    pub(super) fn sequence_receiver(&self, fd: &decls::FnDecl) -> bool {
        let (Some(Ty::Param(i)), Some(tr)) = (&fd.self_ty, self.rows.role_trait(Role::Iteration))
        else {
            return false;
        };
        fd.bounds.iter().any(|(j, b)| i == j && b.tr == tr)
    }

    /// R01.10.1: stream (bindings, expression) pairs. Both the comparison
    /// and the stored entry see the same evaluation of the expression.
    pub(super) fn fold_source(&mut self, seq: &next::Expr) -> TExpr {
        let (next::Expr::Generator(g), Some(gen), Some(view)) = (
            seq,
            self.role_structs.role_struct(Role::Recipe),
            self.role_structs.role_struct(Role::Comprehension),
        ) else {
            return self.expr(seq, None);
        };
        let Some(body) = g.body() else {
            return self.unread(self.at(seq));
        };
        let clauses: Vec<_> = g.clauses().collect();
        let at = self.at(seq);
        let mut walk = Vec::new();
        let key_ty = self.new_ty(VarKind::Element, at);
        let value_ty = self.new_ty(VarKind::Element, at);
        let pair_ty = self.new_ty(VarKind::Element, at);
        let emit = |cx: &mut Self, vars: &[VarRef]| {
            let read = |&v: &VarRef| TExpr {
                kind: TK::Var(v),
                ty: cx.var_ty(v),
                span: at,
            };
            let key = match vars {
                [one] => read(one),
                many => {
                    let parts = many
                        .iter()
                        .map(read)
                        .map(|k| CallArg::held(None, k, at))
                        .collect();
                    cx.nest_parts(parts, at)
                }
            };
            let key = cx.coerce(key, &key_ty, Why::Elem);
            let value = cx.expr_to(&body, &value_ty, Why::Elem);
            let pair = cx.nest_parts(
                vec![CallArg::held(None, key, at), CallArg::held(None, value, at)],
                at,
            );
            TStmt::Yield(cx.coerce(pair, &pair_ty, Why::Elem))
        };
        self.open_scope();
        self.comp_clauses(&clauses, Some(&mut Vec::new()), &emit, at, &mut walk);
        self.close_scope(at);
        let recipe = self.recipe_body(gen, pair_ty, Vec::new(), walk, at);
        let sets = (0..self.items.s(view).n_sets)
            .map(|_| self.new_set())
            .collect();
        let source = self.construct(
            view,
            vec![key_ty, value_ty],
            sets,
            &[CallArg::held(None, recipe, at)],
            at,
            None,
        );
        self.solve();
        source
    }

    fn recipe_arg(
        &mut self,
        arg: TArg,
        span: Span,
        pre: &mut Vec<TStmt>,
        takes: &mut Vec<VarRef>,
    ) -> TArg {
        let items = self.items;
        let borrowed = |v: &TExpr| {
            matches!(v.kind, TK::Var(_)) && !v.ty.copied(&cpl_items::fields::fields(items))
        };
        let mut capture = |v: TExpr| {
            if borrowed(&v) {
                return v;
            }
            let ty = v.ty.clone();
            let t = self.temp("$arg", ty.clone());
            pre.push(TStmt::Let(t, v));
            takes.push(t);
            TExpr {
                kind: TK::Var(t),
                ty,
                span,
            }
        };
        let TArg::Value(mut v) = arg else { return arg };
        if let TK::Pack(mut pack) = v.kind {
            if let TK::Struct(fields) = &mut pack.kind {
                // With no loans, evaluate the ordinary tuple once in argument
                // order. Repacking its fields on each walk would turn owned
                // buffers into borrowed fields that readers may need to clone.
                if !fields.iter().any(borrowed) {
                    return TArg::Value(capture(*pack));
                }
                // A mixed pack must keep borrowing places through the last walk.
                *fields = std::mem::take(fields).into_iter().map(capture).collect();
                v.kind = TK::Pack(pack);
                return TArg::Value(v);
            }
            v.kind = TK::Pack(pack);
        }
        TArg::Value(capture(v))
    }

    /// `MaxSub.of`: a self-less fn of struct `d` named without a call is a fn value (R02.1.3).
    pub(super) fn static_fn_value(
        &mut self,
        d: StructId,
        written: &[next::Type],
        name: Called<'_>,
        written_targs: &[Ty],
        span: Span,
    ) -> Option<TExpr> {
        let m = super::member::member_of(&self.items.s(d).methods, name)?;
        let f = self.items.f(m);
        if f.getter || f.self_mode != SelfMode::None {
            return None;
        }
        self.no_targs(name, written_targs, span);
        let mut pre = Vec::new();
        let given: Vec<Ty> = (written.iter().take(self.items.s(d).generics.len()))
            .map(|t| self.body_ty_open(t, &[], &mut pre, true))
            .collect();
        let given = self.shapes.with_defaults_of(d, &given);
        let f = self.fnref(m, given, Vec::new(), span);
        let targs = f.targs.clone();
        self.resolve_member(name, Resolution::Method { fn_: m, targs });
        let v = self.fn_item_value(f, span);
        Some(block(pre, v))
    }

    /// Fn item `f` as a value. A `-> yields T` fn's is the fn that gives the value of a call
    /// held, `(ps) => f(ps)`, so calling it makes a generator value (R07.6.2).
    pub(super) fn fn_item_value(&mut self, f: FnRef, span: Span) -> TExpr {
        let generator = matches!(self.items.f(f.decl).region, Some((false, _)));
        let (ps, _) = self.clo_sig(&CloRef::Item(f.clone()));
        if !generator
            || self.role_structs.role_struct(Role::Recipe).is_none()
            || ps.iter().any(|p| matches!(p, Ty::Mut(_)))
        {
            return TExpr {
                kind: TK::FnItem(f.clone()),
                ty: Ty::Clo(Box::new(CloRef::Item(f))),
                span,
            };
        }
        let id = self.new_lambda(LambdaInfo::new(ps.clone(), Ty::Unit, self.b.decl));
        self.b.env.scopes.push(HashMap::new());
        let mut ids = Vec::new();
        let mut args = Vec::new();
        for (i, t) in ps.iter().enumerate() {
            let v = self.temp(&format!("$param{i}"), t.clone());
            ids.extend(Self::bound_slot(v));
            args.push(TArg::Value(TExpr {
                kind: TK::Var(v),
                ty: t.clone(),
                span,
            }));
        }
        let ty = self.ret_ty(&f);
        let call = TExpr {
            kind: TK::Call {
                f,
                recv: None,
                args,
            },
            ty,
            span,
        };
        let body = self.recipe(Vec::new(), call);
        self.b.env.scopes.pop();
        if let Some(l) = self.sticky.lambdas.get_mut(&id) {
            l.ret = body.ty.clone();
        }
        TExpr {
            kind: TK::Lambda {
                id,
                params: ids,
                body: Box::new(body),
            },
            ty: self.lambda_ty(id),
            span,
        }
    }

    /// A single generator and an indexed sequence can be compared in one walk.
    pub(super) fn walk_equality(
        &mut self,
        op: CmpOp,
        a: &TExpr,
        b: &TExpr,
    ) -> Option<(FnId, bool)> {
        if !matches!(op, CmpOp::Eq | CmpOp::Ne) {
            return None;
        }
        let gen = self.role_structs.role_struct(Role::Recipe)?;
        let Ty::Struct(left, ..) = self.shallow_ref(&a.ty) else {
            return None;
        };
        let Ty::Struct(right, ..) = self.shallow_ref(&b.ty) else {
            return None;
        };
        if (*left == gen) == (*right == gen) {
            return None;
        }
        let reverse = *right == gen;
        let other = if reverse { &a.ty } else { &b.ty };
        // Leave the exact positional and element bounds to the library signature.
        if !self.has_impl(
            self.shallow_ref(other),
            self.rows.role_trait(Role::Iteration)?,
        ) {
            return None;
        }
        Some((self.rows.role_fn(Role::WalkEqual)?, reverse))
    }

    pub(super) fn compare_walk(
        &mut self,
        decl: FnId,
        reverse: bool,
        op: CmpOp,
        a: TExpr,
        b: TExpr,
        span: Span,
    ) -> TExpr {
        let mut pre = Vec::new();
        let (g, other) = if reverse {
            // Evaluate the left source before creating the generator on the right.
            let tmp = self.temp("$lhs", a.ty.clone());
            let read = TExpr {
                kind: TK::Var(tmp),
                ty: a.ty.clone(),
                span: a.span,
            };
            pre.push(TStmt::Let(tmp, a));
            (b, read)
        } else {
            (a, b)
        };
        let f = self.fnref(decl, Vec::new(), Vec::new(), span);
        let args = [g, other].map(|v| {
            let at = v.span;
            CallArg::held(None, v, at)
        });
        let mut eq = self.call_fn(f, None, &args, span, Some(&Ty::Bool));
        if op == CmpOp::Ne {
            eq = TExpr {
                kind: TK::Not(Box::new(eq)),
                ty: Ty::Bool,
                span,
            };
        }
        block(pre, eq)
    }

    /// The element a `for` over a generator value walks.
    pub(super) fn recipe_walk(&mut self, e: &TExpr) -> Option<Ty> {
        match self.shallow(&e.ty) {
            Ty::Struct(s, targs, _) if Some(s) == self.role_structs.role_struct(Role::Recipe) => {
                targs.first().cloned()
            }
            _ => None,
        }
    }

    /// `for x in g` with `g` a generator value: run its closure, with the body at each `yield`.
    pub(super) fn value_walk(
        &mut self,
        elem: Ty,
        g: TExpr,
        each: impl FnOnce(&mut Self, Ty) -> (VarRef, TExpr),
        out: &mut Vec<TStmt>,
    ) {
        let Ty::Struct(s, targs, sets) = self.shallow(&g.ty) else {
            return;
        };
        let fty = Subst {
            tys: &targs,
            sets: &sets,
        }
        .ty(&self.items.s(s).fields[0].1);
        let span = g.span;
        let run = TExpr {
            kind: TK::Field(Box::new(g), 0),
            ty: fty,
            span,
        };
        let (var, body) = each(self, elem);
        out.push(TStmt::Region {
            callee: Callee::Value(Box::new(run)),
            recv: None,
            args: Vec::new(),
            var,
            lend: false,
            bound: false,
            body,
        });
    }
}
