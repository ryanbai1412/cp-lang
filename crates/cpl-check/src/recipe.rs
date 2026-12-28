//! A `-> yields T` call made outside a `for` is a value: the call held, walked by each `for` over
//! it, which reruns it from the start (R07.6.2).
use super::expr::block;
use super::member::Called;
use super::*;
use cpl_items::decls::Role;
use cpl_ty::ty::Cause;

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
                    return TExpr {
                        kind: TK::Error,
                        ty: Ty::Error(Cause::Pending),
                        span,
                    };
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
        let mut hold = |c: &mut Self, a: TArg| match a {
            TArg::Value(v)
                if !matches!(v.kind, TK::Var(_))
                    || v.ty.copied(&cpl_items::fields::fields(c.items)) =>
            {
                let ty = v.ty.clone();
                let t = c.temp("$arg", ty.clone());
                pre.push(TStmt::Let(t, v));
                TArg::Value(TExpr {
                    kind: TK::Var(t),
                    ty,
                    span,
                })
            }
            a => a,
        };
        let recv = recv.map(|r| Box::new(hold(self, *r)));
        let args = args.into_iter().map(|a| hold(self, a)).collect();
        self.b.scopes.push(HashMap::new());
        let var = self.temp("$item", elem.clone());
        self.b.scopes.pop();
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
        let id = self.new_lambda(LambdaInfo {
            params: Vec::new(),
            ret: Ty::Unit,
            owner: self.b.decl,
            group: Vec::new(),
            yields: Some(elem.clone()),
            written: Vec::new(),
            moving: false,
            owned: false,
        });
        let lambda = TExpr {
            kind: TK::Lambda {
                id,
                params: Vec::new(),
                body: Box::new(unit(TK::Block(vec![walk], None))),
            },
            ty: self.lambda_ty(id),
            span,
        };
        let sets: Vec<SetTy> = (0..self.items.s(gen).n_sets)
            .map(|_| self.new_set())
            .collect();
        let field = Subst {
            tys: std::slice::from_ref(&elem),
            sets: &sets,
        }
        .ty(&self.items.s(gen).fields[0].1);
        let ty = Ty::Struct(gen, vec![elem], sets);
        let field = self.fresh_sets(&field);
        let run = self.coerce(lambda, &field);
        block(
            pre,
            TExpr {
                kind: TK::Struct(vec![run]),
                ty,
                span,
            },
        )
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
        let id = self.new_lambda(LambdaInfo {
            params: ps.clone(),
            ret: Ty::Unit,
            owner: self.b.decl,
            group: Vec::new(),
            yields: None,
            written: Vec::new(),
            moving: false,
            owned: false,
        });
        self.b.scopes.push(HashMap::new());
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
        self.b.scopes.pop();
        if let Some(l) = self.lambdas.get_mut(&id) {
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
