//! A made fn's body (`decls::Body::Synth`): each closed variant typed as the source it stands
//! for, through ordinary resolution, so lower builds it as it would that source (R08.1.6, R02.7,
//! R04.2.10, R08.4.1). Every variant over fields is built from one per-field typed expansion,
//! [`Infer::per_field`], which std's `fields(a)` unrolling reuses once derived bodies are std's.
use super::call::CallArg;
use super::member::Called;
use super::*;
use cpl_items::decls::Role;
use cpl_items::SynthBody;

impl<'a> Infer<'a> {
    /// The body `b` of made fn `f`, its receiver and parameters bound to `params`.
    pub(super) fn synth_body(
        &mut self,
        f: &decls::FnDecl,
        b: &SynthBody,
        params: &[LocalId],
        ret: &Ty,
    ) -> TExpr {
        // Said at the derive that made it.
        self.b.item = f.span.item.clone();
        let span = f.span.span;
        let mut vars: Vec<(TExpr, bool)> = Vec::new();
        if let Some(l) = self.b.env.self_local {
            vars.push((self.local_value(l, span), false));
        }
        for (&l, p) in params.iter().zip(&f.params) {
            vars.push((self.local_value(l, span), p.mutable));
        }
        let Some((first, _)) = vars.first().cloned() else {
            return self.synth_static(f, b, ret, span);
        };
        // The trait this fn's derived impl is of, whose fns its fields' impls give.
        let tr = match f.owner {
            Some(Owner::Impl(k)) => Some(self.items.imp(k).trait_.tr),
            _ => None,
        };
        let rest: Vec<TArg> = (vars[1..].iter().cloned())
            .map(|(v, m)| if m { TArg::Mut(v) } else { TArg::Value(v) })
            .collect();
        match b {
            SynthBody::EqFields(fs) => self.fields_cmp(false, &vars, fs, span),
            SynthBody::LtFields(fs) => self.fields_cmp(true, &vars, fs, span),
            SynthBody::VariantCmp { lt, variants } => self.variant_cmp(*lt, &vars, variants, span),
            SynthBody::EachField { method, fields } => {
                let ty = self.shallow(&first.ty);
                let clone = tr.is_some_and(|t| self.items.t(t).copies_fns);
                self.made_struct(&ty, fields, span, |cx, n, t| {
                    let x = cx.field_named(&first, n, span);
                    // A field that copies, such as a fn, copies: a struct holding a closure
                    // clones normally (R05.10.16).
                    if clone && t.copied(&cpl_items::fields::fields(cx.items)) {
                        return x;
                    }
                    cx.method_named(x, (*method, tr), Vec::new(), span)
                })
            }
            SynthBody::VariantEach { method, variants } => {
                self.variant_each(first, (*method, tr), variants, span)
            }
            SynthBody::MadeEach { method, fields } => {
                self.made_struct(ret, fields, span, |cx, _, t| {
                    cx.read_as(first.clone(), *method, t, span)
                })
            }
            SynthBody::PackFields { method, fields } => {
                let packed = self.pack_fields(&first, fields, tr, span);
                self.method_named(packed, (*method, tr), rest, span)
            }
            SynthBody::VariantName { method, variants } => {
                self.variant_name(first, (*method, tr), rest, variants, span)
            }
            SynthBody::VariantPack { method, variants } => {
                self.variant_pack(&first, (*method, tr), &rest, variants, span)
            }
            SynthBody::VariantByTag { method, variants } => {
                self.variant_by_tag(&first, *method, variants, ret, span)
            }
            SynthBody::Getter(n) => self.field_named(&first, *n, span),
            SynthBody::SelfValue => first,
            SynthBody::Without { added, kept } => {
                let given: Vec<TExpr> = vars[1..].iter().map(|(v, _)| v.clone()).collect();
                let all: Vec<Sym> = added.iter().chain(kept).copied().collect();
                self.made_struct(ret, &all, span, |cx, n, _| {
                    match added.iter().position(|a| *a == n) {
                        Some(k) => given[k].clone(),
                        None => cx.field_named(&first, n, span),
                    }
                })
            }
            SynthBody::ProductNth { nth, count, fields } => {
                let tys = self.struct_field_tys(ret, span);
                self.made_struct(ret, fields, span, |cx, n, t| {
                    let i = fields.iter().position(|f| *f == n).unwrap_or(0);
                    let after = cx.counts(&tys[i + 1..], *count, span);
                    let size = cx.type_count(t, *count, span);
                    let k = cx.binary(BinOp::Div, first.clone(), after, span);
                    let k = cx.binary(BinOp::Rem, k, size, span);
                    let arg = [CallArg::held(None, k, span)];
                    let at = cx.called(*nth, span);
                    (cx.type_static(t.clone(), at, Some(&arg), span))
                        .unwrap_or_else(|| cx.unsaid_node(span))
                })
            }
            SynthBody::ProductOrd { ord, count, fields } => {
                let ty = first.ty.clone();
                let ords = self.per_field(&ty, fields, span, |cx, n, _| {
                    let x = cx.field_named(&first, n, span);
                    let at = cx.called(*ord, span);
                    cx.member_on(x, at, None, span, Some(&Ty::Int), &[])
                });
                let counts =
                    self.per_field(&ty, fields, span, |cx, _, t| cx.type_count(t, *count, span));
                let mut acc: Option<TExpr> = None;
                for (o, c) in ords.into_iter().zip(counts) {
                    acc = Some(match acc {
                        None => o,
                        Some(a) => {
                            let a = self.binary(BinOp::Mul, a, c, span);
                            self.binary(BinOp::Add, a, o, span)
                        }
                    });
                }
                acc.unwrap_or_else(|| lit(TK::Int(0), Ty::Int, span))
            }
            SynthBody::EnumToInt(_) => self.enum_to_int(first, span),
            SynthBody::IntToEnum { .. } => self.int_to_enum(first, ret, span),
            SynthBody::Laws { laws, keys, of } => {
                self.laws_list(&first, laws, keys, *of, ret, span)
            }
            SynthBody::ProductCount { .. }
            | SynthBody::WithDefaults(_)
            | SynthBody::EnumCount(_)
            | SynthBody::MadeStatic { .. } => self.synth_static(f, b, ret, span),
        }
    }

    /// `a.x == b.x and ..` of the first two of `vars`, or with `lt`, `a.x < b.x or (a.x == b.x
    /// and ..)`, lexicographic in declaration order (R08.1.6).
    fn fields_cmp(&mut self, lt: bool, vars: &[(TExpr, bool)], fs: &[Sym], span: Span) -> TExpr {
        let Some((first, _)) = vars.first() else {
            return self.unsaid_node(span);
        };
        let ty = first.ty.clone();
        let eqs = self.per_field(&ty, fs, span, |cx, n, _| {
            cx.field_cmp(CmpOp::Eq, vars, n, span)
        });
        if !lt {
            let mut out: Option<TExpr> = None;
            for eq in eqs {
                out = Some(match out {
                    None => eq,
                    Some(a) => self.binary(BinOp::And, a, eq, span),
                });
            }
            return out.unwrap_or_else(|| lit(TK::Bool(true), Ty::Bool, span));
        }
        let lts = self.per_field(&ty, fs, span, |cx, n, _| {
            cx.field_cmp(CmpOp::Lt, vars, n, span)
        });
        let mut out: Option<TExpr> = None;
        for (lt, eq) in lts.into_iter().zip(eqs).rev() {
            out = Some(match out {
                None => lt,
                Some(r) => {
                    let tie = self.binary(BinOp::And, eq, r, span);
                    self.binary(BinOp::Or, lt, tie, span)
                }
            });
        }
        out.unwrap_or_else(|| lit(TK::Bool(false), Ty::Bool, span))
    }

    /// Enum `a`'s method `m` on its tag and the payload of the variant it is, packed as
    /// `Pack(tag, Pack(x, ..))` (R08.1.6).
    fn variant_pack(
        &mut self,
        a: &TExpr,
        m: (Sym, Option<TraitId>),
        rest: &[TArg],
        variants: &[Vec<Sym>],
        span: Span,
    ) -> TExpr {
        let Ty::Struct(e, targs, _) = self.shallow(&a.ty) else {
            return self.unsaid_node(span);
        };
        let Some(pack) = self.role_structs.role_struct(Role::Pack) else {
            return self.unsaid_node(span);
        };
        let tag = || lit(TK::Tag(Box::new(a.clone())), Ty::Int, span);
        let mut per = Vec::new();
        for (i, fields) in variants.iter().enumerate() {
            let (p, _) = self.variant_tys(e, &targs, i);
            let pty = Ty::Struct(p, targs.clone(), Vec::new());
            let parts = self.packed(
                &lit(TK::Payload(Box::new(a.clone()), i), pty, span),
                fields,
                span,
            );
            let both_targs = vec![Ty::Int, parts.ty.clone()];
            let args = [
                CallArg::held(None, tag(), span),
                CallArg::held(None, parts, span),
            ];
            let both = self.construct(pack, both_targs, Vec::new(), &args, span, None);
            per.push(self.method_named(both, m, rest.to_vec(), span));
        }
        self.pick(tag(), per, span)
    }

    /// A `@derive_fields` method on enum `a`: on the variant's token, and on
    /// `Pack(token, Pack(x, ..))` for a variant with a payload, so `Ask(3)` with `@tag("Q")`
    /// prints `Q 3`, as it reads (R02.7.2, R10.3.5).
    fn variant_name(
        &mut self,
        a: TExpr,
        m: (Sym, Option<TraitId>),
        rest: Vec<TArg>,
        variants: &[(Sym, String)],
        span: Span,
    ) -> TExpr {
        let (Ty::Struct(e, targs, _), Some(pack)) = (
            self.shallow(&a.ty),
            self.role_structs.role_struct(Role::Pack),
        ) else {
            return self.unsaid_node(span);
        };
        let tag = self.enum_tag(a.clone());
        let mut per = Vec::new();
        for (i, (_, token)) in variants.iter().enumerate() {
            let name = self.text_value(token.clone(), span);
            let (p, _) = self.variant_tys(e, &targs, i);
            let fields: Vec<Sym> = self.items.s(p).fields.iter().map(|f| f.0).collect();
            if fields.is_empty() {
                per.push(self.method_named(name, m, rest.clone(), span));
                continue;
            }
            let pty = Ty::Struct(p, targs.clone(), Vec::new());
            let payload = lit(TK::Payload(Box::new(a.clone()), i), pty, span);
            let parts = self.packed(&payload, &fields, span);
            let both_targs = vec![name.ty.clone(), parts.ty.clone()];
            let args = [
                CallArg::held(None, name, span),
                CallArg::held(None, parts, span),
            ];
            let both = self.construct(pack, both_targs, Vec::new(), &args, span, None);
            per.push(self.method_named(both, m, rest.clone(), span));
        }
        self.pick(tag, per, span)
    }

    /// Enums `a` and `b` compared as `SynthBody::VariantCmp` says: by tag, then the payload of
    /// the variant both are (R08.1.6).
    fn variant_cmp(
        &mut self,
        lt: bool,
        vars: &[(TExpr, bool)],
        variants: &[Vec<Sym>],
        span: Span,
    ) -> TExpr {
        let [(a, _), (b, _), ..] = vars else {
            return self.unsaid_node(span);
        };
        let Ty::Struct(e, targs, _) = self.shallow(&a.ty) else {
            return self.unsaid_node(span);
        };
        let tag = |x: &TExpr| lit(TK::Tag(Box::new(x.clone())), Ty::Int, span);
        let mut per = Vec::new();
        for (i, fields) in variants.iter().enumerate() {
            let (p, _) = self.variant_tys(e, &targs, i);
            let pty = Ty::Struct(p, targs.clone(), Vec::new());
            let pay = |x: &TExpr| {
                (
                    lit(TK::Payload(Box::new(x.clone()), i), pty.clone(), span),
                    false,
                )
            };
            per.push(self.fields_cmp(lt, &[pay(a), pay(b)], fields, span));
        }
        let by = |op| {
            lit(
                TK::Cmp(op, Box::new(tag(a)), Box::new(tag(b))),
                Ty::Bool,
                span,
            )
        };
        let picked = self.pick(tag(a), per, span);
        let same = self.binary(BinOp::And, by(CmpOp::Eq), picked, span);
        match lt {
            true => self.binary(BinOp::Or, by(CmpOp::Lt), same, span),
            false => same,
        }
    }

    /// `match a: E.V(x, ..) => E.V(x.m(), ..)`: enum `a` rebuilt as the variant it is, each
    /// payload field through `m` (R05.2.2).
    fn variant_each(
        &mut self,
        first: TExpr,
        m: (Sym, Option<TraitId>),
        variants: &[Vec<Sym>],
        span: Span,
    ) -> TExpr {
        let ty = self.shallow(&first.ty);
        let Ty::Struct(e, targs, _) = ty.clone() else {
            return self.unsaid_node(span);
        };
        let clone = m.1.is_some_and(|t| self.items.t(t).copies_fns);
        let t = self.temp("$enum", ty.clone());
        let v = lit(TK::Var(t), ty.clone(), span);
        let made = (variants.iter().enumerate())
            .map(|(i, fields)| {
                let (p, _) = self.variant_tys(e, &targs, i);
                let pty = Ty::Struct(p, targs.clone(), Vec::new());
                let pay = lit(TK::Payload(Box::new(v.clone()), i), pty.clone(), span);
                let built = self.made_struct(&pty, fields, span, |cx, n, t| {
                    let x = cx.field_named(&pay, n, span);
                    if clone && t.copied(&cpl_items::fields::fields(cx.items)) {
                        return x;
                    }
                    cx.method_named(x, m, Vec::new(), span)
                });
                lit(TK::Variant(i, Box::new(built)), ty.clone(), span)
            })
            .collect();
        let tag = lit(TK::Tag(Box::new(v)), Ty::Int, span);
        let out = self.pick(tag, made, span);
        lit(
            TK::Block(vec![TStmt::Let(t, first)], Some(Box::new(out))),
            ty,
            span,
        )
    }

    /// An enum's value as the `Int` its variant stands for.
    fn enum_to_int(&mut self, first: TExpr, span: Span) -> TExpr {
        let Ty::Struct(e, ..) = self.shallow(&first.ty) else {
            return self.unsaid_node(span);
        };
        let values = self.items.s(e).values.clone();
        let tag = self.enum_tag(first);
        let ints = values
            .iter()
            .map(|&k| lit(TK::Int(k), Ty::Int, span))
            .collect();
        self.pick(tag, ints, span)
    }

    /// A made fn with no receiver or parameter: a domain's size, or a struct each field's type
    /// makes.
    fn synth_static(&mut self, f: &decls::FnDecl, b: &SynthBody, ret: &Ty, span: Span) -> TExpr {
        match b {
            SynthBody::MadeStatic { method, fields } => {
                self.made_struct(ret, fields, span, |cx, _, t| {
                    let at = cx.called(*method, span);
                    (cx.type_static(t.clone(), at, Some(&[]), span))
                        .unwrap_or_else(|| cx.unsaid_node(span))
                })
            }
            SynthBody::WithDefaults(method) => {
                let given = (0..f.generics.len()).map(Ty::Param).collect();
                let target = self.fnref(*method, given, Vec::new(), span);
                self.call_fn(target, None, &[], span, Some(ret))
            }
            SynthBody::EnumCount(n) => lit(TK::Int(*n as i64), Ty::Int, span),
            SynthBody::ProductCount { count, .. } => {
                let of = (f.self_ty.clone())
                    .or_else(|| match f.owner {
                        Some(Owner::Impl(k)) => Some(self.items.imp(k).for_.clone()),
                        _ => None,
                    })
                    .unwrap_or_else(|| Ty::Error(self.unsaid(span)));
                let tys = self.struct_field_tys(&of, span);
                self.counts(&tys, *count, span)
            }
            _ => self.unsaid_node(span),
        }
    }

    fn local_value(&self, l: LocalId, span: Span) -> TExpr {
        let ty = self.b.env.locals[l].ty.clone();
        lit(TK::Var(VarRef::Local(l)), ty, span)
    }

    fn called(&self, s: Sym, span: Span) -> Called<'a> {
        let items: &'a dyn Items = self.items;
        Called {
            id: None,
            text: items.text(s),
            sym: Some(s),
            span,
        }
    }

    /// `recv.m(args)`: the `m` of `recv`'s impl of the trait this fn's impl is of, as
    /// `Trait.m(recv, ..)` finds it (R08.1.4), or by bound for a parameter.
    fn method_named(
        &mut self,
        recv: TExpr,
        (m, tr): (Sym, Option<TraitId>),
        args: Vec<TArg>,
        span: Span,
    ) -> TExpr {
        let args: Vec<CallArg> = (args.into_iter())
            .map(|a| match a {
                TArg::Value(v) => CallArg::held(None, v, span),
                TArg::Mut(v) => CallArg {
                    mutable: true,
                    ..CallArg::held(None, v, span)
                },
            })
            .collect();
        let rt = self.shallow_ref(&recv.ty);
        let of_impl = (!matches!(rt, Ty::Param(_) | Ty::Var(_)))
            .then(|| self.impls().impl_member(rt, m, tr))
            .flatten();
        let Some(decls::Member::Method(id, ts, ss)) = of_impl else {
            let at = self.called(m, span);
            return self.member_on(recv, at, Some(&args), span, None, &[]);
        };
        let f = self.fnref(id, ts, ss, span);
        let recv = self.recv_arg(id, recv, span);
        self.call_method(f, recv, None, Some(&args), span, None)
    }

    /// `p.m<T>()`: a value of type `t` its maker `p` reads, held to the field it fills by the
    /// caller.
    fn read_as(&mut self, p: TExpr, m: Sym, t: &Ty, span: Span) -> TExpr {
        let at = self.called(m, span);
        self.member_on(p, at, Some(&[]), span, Some(t), std::slice::from_ref(t))
    }

    fn struct_field_tys(&mut self, t: &Ty, span: Span) -> Vec<Ty> {
        match self.field_tys(t) {
            Some((_, tys)) => tys,
            None => {
                self.err(span, Msg::internal("a made fn's struct has no fields"));
                Vec::new()
            }
        }
    }

    /// Field `n` of struct value `base`.
    pub(super) fn field_named(&mut self, base: &TExpr, n: Sym, span: Span) -> TExpr {
        let Some((s, tys)) = self.field_tys(&base.ty) else {
            return self.unsaid_node(span);
        };
        match self.items.s(s).fields.iter().position(|(f, _)| *f == n) {
            Some(i) => lit(TK::Field(Box::new(base.clone()), i), tys[i].clone(), span),
            None => self.unsaid_node(span),
        }
    }

    /// `a.n op b.n`, of the first two of `vars`.
    fn field_cmp(&mut self, op: CmpOp, vars: &[(TExpr, bool)], n: Sym, span: Span) -> TExpr {
        let [(a, _), (b, _), ..] = vars else {
            return self.unsaid_node(span);
        };
        let (x, y) = (self.field_named(a, n, span), self.field_named(b, n, span));
        self.ordered(op, x, y, span)
    }

    /// `each(name, type)` for each of `fields` of struct type `ty`, in `fields`' order: the one
    /// per-field typed expansion the variants over fields share.
    fn per_field(
        &mut self,
        ty: &Ty,
        fields: &[Sym],
        span: Span,
        mut each: impl FnMut(&mut Self, Sym, &Ty) -> TExpr,
    ) -> Vec<TExpr> {
        let Some((s, tys)) = self.field_tys(ty) else {
            return vec![self.unsaid_node(span)];
        };
        let names: Vec<Sym> = self.items.s(s).fields.iter().map(|(n, _)| *n).collect();
        let mut out = Vec::new();
        for &n in fields {
            match names.iter().position(|f| *f == n) {
                Some(i) => out.push(each(self, n, &tys[i])),
                None => {
                    let said = self.fail(
                        span,
                        Msg::internal("a made fn names a field its struct lacks"),
                    );
                    out.push(Self::error_said(span, said));
                }
            }
        }
        out
    }

    /// Struct `ty` with each of its fields `value(name, type)`; every field must be in `fields`.
    fn made_struct(
        &mut self,
        ty: &Ty,
        fields: &[Sym],
        span: Span,
        mut value: impl FnMut(&mut Self, Sym, &Ty) -> TExpr,
    ) -> TExpr {
        let Some((s, _)) = self.field_tys(ty) else {
            return self.unsaid_node(span);
        };
        let names: Vec<Sym> = self.items.s(s).fields.iter().map(|(n, _)| *n).collect();
        if names.iter().any(|n| !fields.contains(n)) {
            let said = self.fail(span, Msg::internal("a made struct leaves a field out"));
            return Self::error_said(span, said);
        }
        let vals = self.per_field(ty, &names, span, |cx, n, t| {
            let v = value(cx, n, t);
            let k = names.iter().position(|f| *f == n).unwrap_or_default();
            cx.coerce(v, t, Why::Field(s, k))
        });
        lit(TK::Struct(vals), ty.clone(), span)
    }

    /// `Pack(a.x, Pack(a.y, ()))` over the `@role(pack)` struct.
    fn packed(&mut self, a: &TExpr, fields: &[Sym], span: Span) -> TExpr {
        self.pack_fields(a, fields, None, span)
    }

    fn pack_fields(&mut self, a: &TExpr, fields: &[Sym], tr: Option<TraitId>, span: Span) -> TExpr {
        let Some(pack) = self.role_structs.role_struct(Role::Pack) else {
            let said = self.fail(span, Msg::internal("no struct has `@role(pack)`"));
            return Self::error_said(span, said);
        };
        let ty = a.ty.clone();
        let named = tr.is_some() && tr == self.rows.role_trait(Role::DeriveNamed);
        let xs = self.per_field(&ty, fields, span, |cx, n, _| {
            let field = cx.field_named(a, n, span);
            if !named {
                return field;
            }
            let label = cx.text_value(cx.syms.text(n).to_owned(), span);
            let types = vec![label.ty.clone(), field.ty.clone()];
            let args = [
                CallArg::held(None, label, span),
                CallArg::held(None, field, span),
            ];
            cx.construct(pack, types, Vec::new(), &args, span, None)
        });
        let mut out = lit(TK::Unit, Ty::Unit, span);
        for x in xs.into_iter().rev() {
            let targs = vec![x.ty.clone(), out.ty.clone()];
            let args = [CallArg::held(None, x, span), CallArg::held(None, out, span)];
            out = self.construct(pack, targs, Vec::new(), &args, span, None);
        }
        out
    }

    /// `T.count` of each of `tys`, multiplied; `1` for none.
    fn counts(&mut self, tys: &[Ty], count: Sym, span: Span) -> TExpr {
        let mut out: Option<TExpr> = None;
        for t in tys {
            let c = self.type_count(t, count, span);
            out = Some(match out {
                None => c,
                Some(a) => self.binary(BinOp::Mul, a, c, span),
            });
        }
        out.unwrap_or_else(|| lit(TK::Int(1), Ty::Int, span))
    }

    fn type_count(&mut self, t: &Ty, count: Sym, span: Span) -> TExpr {
        let at = self.called(count, span);
        (self.type_static(t.clone(), at, None, span)).unwrap_or_else(|| self.unsaid_node(span))
    }

    /// `choices[k]` for the `Int` `k`, the last when `k` is past the others.
    fn pick(&mut self, k: TExpr, mut choices: Vec<TExpr>, span: Span) -> TExpr {
        let Some(mut out) = choices.pop() else {
            return self.unsaid_node(span);
        };
        if choices.is_empty() {
            return out;
        }
        let t = self.temp("$tag", Ty::Int);
        let ty = out.ty.clone();
        for (i, c) in choices.into_iter().enumerate().rev() {
            let at = lit(TK::Var(t), Ty::Int, span);
            let is = lit(
                TK::Cmp(
                    CmpOp::Eq,
                    Box::new(at),
                    Box::new(lit(TK::Int(i as i64), Ty::Int, span)),
                ),
                Ty::Bool,
                span,
            );
            out = lit(
                TK::If(Box::new(is), Box::new(c), Box::new(out)),
                ty.clone(),
                span,
            );
        }
        lit(
            TK::Block(vec![TStmt::Let(t, k)], Some(Box::new(out))),
            ty,
            span,
        )
    }

    /// `E(x)` for a payload-free enum `ret`: `x` through the `@role(variant_check)` fn, then the
    /// variant whose `Int` it is.
    fn int_to_enum(&mut self, x: TExpr, ret: &Ty, span: Span) -> TExpr {
        let Ty::Struct(e, ..) = self.shallow(ret) else {
            return self.unsaid_node(span);
        };
        let values = self.items.s(e).values.clone();
        let is = |k: i64| {
            let k = lit(TK::Int(k), Ty::Int, span);
            lit(
                TK::Cmp(CmpOp::Eq, Box::new(x.clone()), Box::new(k)),
                Ty::Bool,
                span,
            )
        };
        let known = (values.iter().map(|&k| is(k)))
            .reduce(|a, b| lit(TK::Bin(BinOp::Or, Box::new(a), Box::new(b)), Ty::Bool, span))
            .unwrap_or_else(|| lit(TK::Bool(false), Ty::Bool, span));
        let checked = self.marked_call(
            self.rows.role_fn(Role::VariantCheck),
            "role(variant_check)",
            vec![known],
            span,
        );
        let n = values.len();
        let mut out = self.variant(e, n.saturating_sub(1), Vec::new(), &[], span);
        for i in (0..n.saturating_sub(1)).rev() {
            let v = self.variant(e, i, Vec::new(), &[], span);
            out = lit(
                TK::If(Box::new(is(values[i])), Box::new(v), Box::new(out)),
                ret.clone(),
                span,
            );
        }
        lit(
            TK::Block(vec![TStmt::Expr(checked)], Some(Box::new(out))),
            ret.clone(),
            span,
        )
    }

    /// `match p.variant([tags]): 0: E.A(p.m<F>(), ..) ..`: the enum `ret` its maker `p` reads by
    /// tag through the `@role(variant_tag)` member, each payload field at its own type.
    fn variant_by_tag(
        &mut self,
        p: &TExpr,
        m: Sym,
        variants: &[(Sym, String, usize)],
        ret: &Ty,
        span: Span,
    ) -> TExpr {
        let Ty::Struct(e, targs, _) = self.shallow(ret) else {
            return self.unsaid_node(span);
        };
        let Some(read_tag) = self.rows.role_fn(Role::VariantTag) else {
            return self.unsaid_node(span);
        };
        let read_tag = self.items.f(read_tag).name.clone();
        let tags = (variants.iter())
            .map(|(_, token, _)| self.text_value(token.clone(), span))
            .collect();
        let tags = self.list_of(tags, span);
        let tag = self.method_call(p.clone(), &read_tag, vec![TArg::Value(tags)], span, false);
        let made = (0..variants.len())
            .map(|i| {
                let payload = self.items.s(e).variants[i].1;
                let tys =
                    self.struct_field_tys(&Ty::Struct(payload, targs.clone(), Vec::new()), span);
                let args: Vec<CallArg> = (tys.iter())
                    .map(|t| CallArg::held(None, self.read_as(p.clone(), m, t, span), span))
                    .collect();
                self.variant(e, i, targs.clone(), &args, span)
            })
            .collect();
        self.pick(tag, made, span)
    }
}

fn lit(kind: TK, ty: Ty, span: Span) -> TExpr {
    TExpr { kind, ty, span }
}
