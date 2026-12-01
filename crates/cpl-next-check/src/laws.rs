//! A struct's derived `laws` member (`SynthBody::Laws`, R08.3.5, check.md 4d): per law its name,
//! the size of the pool each parameter draws from, and `holds(samples, picks)` calling the law's
//! own fn, already checked once as a `Bool`.
use super::call::CallArg;
use super::lambda::{LamBody, LamParam};
use super::member::Called;
use super::*;
use cpl_next_decls::decls::Role;

impl<'a> Infer<'a> {
    /// `[(name: "assoc", sizes: s => [..], holds: (s, picks) => assoc(me, ..)), ..]`.
    pub(super) fn laws_list(
        &mut self,
        me: &TExpr,
        laws: &[(Sym, Vec<usize>)],
        keys: &[Sym],
        ret: &Ty,
        span: Span,
    ) -> TExpr {
        let (Ty::Struct(_, rows_of, _), Ty::Struct(s, targs, sets)) =
            (self.shallow(ret), self.shallow(&me.ty))
        else {
            return Self::error_node(span);
        };
        let Some(row) = rows_of.first().cloned() else {
            return Self::error_node(span);
        };
        let tys = self.field_tys(&row).map(|(_, t)| t).unwrap_or_default();
        let [name_ty, sizes_ty, holds_ty] = &tys[..] else {
            self.err(
                span,
                Msg::internal("`Lawful`'s row is not (name, sizes, holds)"),
            );
            return Self::error_node(span);
        };
        let own = self.items.s(s).laws.clone();
        let mut rows = Vec::new();
        for (name, picks) in laws {
            let Some(&(_, law)) = own.iter().find(|(n, _)| n == name) else {
                self.err(
                    span,
                    Msg::internal("a derived law names no law of its struct"),
                );
                continue;
            };
            let items: &'a dyn Items = self.items;
            let text = self.text_value(items.text(*name).to_string(), span);
            let text = self.coerce(text, name_ty);
            let sizes = self.law_sizes(picks, keys, sizes_ty, span);
            let sizes = self.coerce(sizes, sizes_ty);
            let law = self.fnref(law, targs.clone(), sets.clone());
            let holds = self.law_holds(me.clone(), law, picks, keys, holds_ty, span);
            let holds = self.coerce(holds, holds_ty);
            let kind = TK::Struct(vec![text, sizes, holds]);
            rows.push(TExpr {
                kind,
                ty: row.clone(),
                span,
            });
        }
        self.list_of(rows, span)
    }

    /// `s => [pool_0(s).len, ..]`, a pool per law parameter.
    fn law_sizes(&mut self, picks: &[usize], keys: &[Sym], want: &Ty, span: Span) -> TExpr {
        let (picks, keys) = (picks.to_vec(), keys.to_vec());
        let body = move |cx: &mut Infer<'a>, xs: Vec<TExpr>, _: &Ty| {
            let ns = (picks.iter())
                .map(|&p| {
                    let pool = cx.pool(&xs[0], &keys, p, span);
                    cx.pool_len(pool, span)
                })
                .collect();
            cx.list_of(ns, span)
        };
        self.lambda_of(
            fresh(1),
            None,
            LamBody::Built(Box::new(body)),
            Some(want),
            span,
        )
    }

    /// `(s, picks) => law(me, pool_0(s)[picks[0]], ..)`.
    fn law_holds(
        &mut self,
        me: TExpr,
        law: FnRef,
        picks: &[usize],
        keys: &[Sym],
        want: &Ty,
        span: Span,
    ) -> TExpr {
        let (picks, keys) = (picks.to_vec(), keys.to_vec());
        let body = move |cx: &mut Infer<'a>, xs: Vec<TExpr>, _: &Ty| {
            let args: Vec<CallArg> = (picks.iter().enumerate())
                .map(|(k, &p)| {
                    let pool = cx.pool(&xs[0], &keys, p, span);
                    let k = TExpr {
                        kind: TK::Int(k as i64),
                        ty: Ty::Int,
                        span,
                    };
                    let at = cx.elem(xs[1].clone(), k, span);
                    CallArg::held(None, cx.elem(pool, at, span), span)
                })
                .collect();
            cx.call_fn(law, Some(TArg::Value(me)), &args, span, Some(&Ty::Bool))
        };
        self.lambda_of(
            fresh(2),
            None,
            LamBody::Built(Box::new(body)),
            Some(want),
            span,
        )
    }

    /// The pool `p` of `samples`: its field `keys[p]`, or all of it when there is one pool.
    fn pool(&mut self, samples: &TExpr, keys: &[Sym], p: usize, span: Span) -> TExpr {
        match keys.get(p) {
            Some(&k) => self.field_named(samples, k, span),
            None => samples.clone(),
        }
    }

    /// A pool's length, through the `@role(counted)` trait's one fn.
    fn pool_len(&mut self, pool: TExpr, span: Span) -> TExpr {
        let counted = self.rows.role_trait(Role::Counted);
        let Some((n, _)) = counted.and_then(|tr| self.methods.trait_fns(tr).first().copied())
        else {
            return Self::error_node(span);
        };
        let items: &'a dyn Items = self.items;
        let at = Called {
            text: items.text(n),
            sym: Some(n),
            span,
        };
        self.member_on(pool, at, None, span, Some(&Ty::Int), &[])
    }
}

fn fresh(n: usize) -> Vec<LamParam> {
    (0..n)
        .map(|_| LamParam {
            pat: None,
            ty: None,
            mutable: false,
        })
        .collect()
}
