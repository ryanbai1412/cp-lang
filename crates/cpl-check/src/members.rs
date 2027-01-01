//! The members a receiver offers: every name that could be one, kept when the lookup a
//! written `recv.name` takes resolves it (editor/features/complete.md §1a).

use super::clash::Clash;
use super::resolved::Called;
use super::*;
use cpl_base::ids::NodeId;

/// `Ty::prim` also gives a bounded integer's representation, not its static receiver.
pub(super) fn primitive(t: &Ty) -> Option<cpl_ty::prim::Prim> {
    t.prim().filter(|&p| Ty::of_prim(p) == *t)
}

/// A member a receiver offers, and what `recv.name` would resolve to.
#[derive(Clone, Debug, PartialEq)]
pub struct Offered {
    pub name: String,
    /// A field, or the method with no type arguments solved yet.
    pub to: Resolution,
    pub fit: TypeFit,
}

/// How the type an offered member gives meets the type its place wants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TypeFit {
    /// Its type could be the wanted one: `is_empty` where a `Bool` goes.
    Fits,
    /// The place wants no known type, or the member's is unknown until it is called.
    Open,
    /// Its type can't be the wanted one.
    Clashes,
}

impl Infer<'_> {
    /// A primitive domain can also answer through its walk. After both lookups
    /// fail, offer the same statics as a bare dot in place of the walk's hole.
    pub(super) fn primitive_fallback(&mut self, from: usize, base: &next::Expr, name: Called<'_>) {
        let (Some(node), Some(n)) = (name.id, super::member::bare_name(base)) else {
            return;
        };
        let Some(p) = self.static_target(&n).and_then(|(t, _)| primitive(&t)) else {
            return;
        };
        let fact = self.b.recorded.resolved[from..]
            .iter_mut()
            .find(|r| r.at.node == node && r.at.item == self.b.item);
        match fact.map(|r| &mut r.to) {
            Some(Resolution::Error {
                wanted: Wanted::Member(hole),
            }) => {
                hole.recv = Ty::of_prim(p);
                hole.base = resolved::MemberBase::Primitive;
            }
            None => self.primitive_hole(p, Some(node), None),
            Some(_) => {}
        }
    }

    pub(super) fn primitive_hole(
        &mut self,
        p: cpl_ty::prim::Prim,
        at: Option<NodeId>,
        want: Option<&Ty>,
    ) {
        let wanted = Wanted::Member(Box::new(MemberHole {
            recv: Ty::of_prim(p),
            base: resolved::MemberBase::Primitive,
            want: want.cloned(),
            offered: Vec::new(),
        }));
        self.resolve(at, Resolution::Error { wanted });
    }

    /// A non-struct name's static receiver, shared by lookup and completion.
    pub(super) fn static_target(&mut self, n: &str) -> Option<(Ty, Option<decls::AliasId>)> {
        let sym = self.b.env.syms.of(self.syms, n);
        if self.lookup(n).is_some() || sym.is_some_and(|s| self.b.generics.contains(&s)) {
            return None;
        }
        let (ty, alias) = if let Some(t) = sym.and_then(|s| self.b.env.local_type(s)) {
            (t.clone(), None)
        } else {
            match self.named(self.b.module, n) {
                Some(decls::Named::Alias(id)) => {
                    let (t, errs) =
                        self.with_body_scope(|at| decls::alias_type(at, id, Vec::new()));
                    if !errs.is_empty() {
                        return None;
                    }
                    (t, Some(id))
                }
                Some(_) => return None,
                None => {
                    let t = sym
                        .and_then(|s| self.b_doms().get(&s).cloned())
                        .or_else(|| self.owned_named(n))
                        .or_else(|| decls::prim_type(n))?;
                    (t, None)
                }
            }
        };
        let t = self.shallow(&ty);
        (!matches!(t, Ty::Error(_) | Ty::Param(_) | Ty::Var(_))).then_some((t, alias))
    }

    /// The members `recv` offers in this body, by name: what completion lists after `recv.`.
    /// Each is answered as `member_on` answers a written name, and leaves no trace.
    pub(super) fn members_of(&mut self, recv: &Ty) -> Vec<Offered> {
        let rt = self.recv_ty(recv);
        if matches!(rt, Ty::Error(_) | Ty::Var(_)) {
            return Vec::new();
        }
        let syms = self.syms;
        let mut names = self.member_names(&rt);
        names.sort_by(|a, b| syms.text(*a).cmp(syms.text(*b)));
        names.dedup();
        (names.into_iter())
            .filter_map(|n| {
                let to = self.probe(|c| c.member_answer(&rt, n))?;
                let name = syms.text(n).to_string();
                Some(Offered {
                    name,
                    to,
                    fit: TypeFit::Open,
                })
            })
            .collect()
    }

    /// What `recv` offers in place of the member `lacked` it lacks: its fields when it has any,
    /// else its methods, those sharing a word with `lacked` first (`max` and `argmax` for
    /// `max_by`).
    pub(super) fn members_listed(&mut self, recv: &Ty, lacked: &str) -> Option<String> {
        let mut offered = self.members_of(recv);
        let words: Vec<&str> = (lacked.split('_')).filter(|w| w.len() >= 3).collect();
        offered.sort_by_key(|o| !words.iter().any(|w| o.name.contains(w)));
        let shown = (offered.iter()).filter(|o| !o.name.starts_with('_'));
        let (fields, methods): (Vec<&Offered>, Vec<&Offered>) =
            shown.partition(|o| matches!(o.to, Resolution::Field { .. }));
        let fields: Vec<&str> = fields.iter().map(|o| o.name.as_str()).collect();
        let methods: Vec<&str> = methods.iter().map(|o| o.name.as_str()).collect();
        match fields.is_empty() {
            false => (cpl_diag::habits::listed(&fields))
                .map(|l| cpl_diag::habits::UNKNOWN_MEMBER_9.say(&[&l])),
            true => (cpl_diag::habits::listed(&methods))
                .map(|l| cpl_diag::habits::UNKNOWN_MEMBER_10.say(&[&l])),
        }
    }

    /// The struct `base` names as a type, `P` or `SegTree<K, T>`, where no value has that name:
    /// what `member` reads `Type.name` of.
    pub(super) fn type_named(&self, base: &next::Expr) -> Option<StructId> {
        let (n, arity) = if let next::Expr::Generic(g) = base {
            let n = g.base().as_ref().and_then(super::member::bare_name)?;
            (n, super::member::written_types(g).len())
        } else {
            (super::member::bare_name(base)?, 0)
        };
        let d = (self.struct_named(self.b.module, &n)).filter(|_| self.lookup(&n).is_none())?;
        Some(self.shapes.by_arity(d, arity))
    }

    /// The type `base` names before a `.`, `P` or `P<A>`, with its written arguments, and
    /// whether it names a struct that no value hides, which it records. A domain's name is the
    /// domain's.
    pub(super) fn type_base(
        &mut self,
        base: &next::Expr,
    ) -> (Option<String>, Vec<next::Type>, bool) {
        let (name, written) = if let next::Expr::Generic(g) = base {
            (g.base(), super::member::written_types(g))
        } else {
            (Some(base.clone()), Vec::new())
        };
        let Some((name, n)) = name.and_then(|x| Some((super::member::bare_name(&x)?, x))) else {
            return (None, Vec::new(), false);
        };
        let dom =
            (self.b.env.syms.of(self.syms, &name)).is_some_and(|s| self.b_doms().get(&s).is_some());
        let hidden = dom || self.lookup(&name).is_some();
        if let Some(d) = (self.struct_named(self.b.module, &name)).filter(|_| !hidden) {
            self.resolve(Self::first_tok(&n), Resolution::Type(TypeRef::Struct(d)));
            return (Some(name), written, true);
        }
        (Some(name), written, false)
    }
    /// What `T.` offers where `T` names struct `d`, beyond its value's members: its variants,
    /// its consts, and the fns with no `self` it or a trait it has an impl of declares
    /// (`P.origin()`, `Str.default()`), as `type_static` finds them. Leaves type variables, so
    /// it runs in a probe.
    pub(super) fn statics_of(&mut self, d: StructId) -> Vec<Offered> {
        let syms = self.syms;
        let offer = |n: &Sym, to| Offered {
            name: syms.text(*n).to_string(),
            to,
            fit: TypeFit::Open,
        };
        let sd = self.items.s(d);
        let mut out: Vec<Offered> = (sd.variants.iter().enumerate())
            .map(|(index, (n, _))| offer(n, Resolution::Variant { enum_: d, index }))
            .collect();
        out.extend(
            sd.consts
                .iter()
                .map(|(n, c)| offer(n, Resolution::Const(*c))),
        );
        let fns = sd.methods.iter().map(|(n, f)| (*n, *f)).collect();
        let at = sd.item.at(Span::default());
        let targs = (0..sd.generics.len())
            .map(|k| self.new_ty_at(VarKind::TypeArg(Generic::Struct(d), k), at.clone()))
            .collect();
        let t = Ty::Struct(d, targs, Vec::new());
        out.extend(self.static_fns(&t, fns));
        out
    }

    fn static_fns(&self, t: &Ty, mut fns: Vec<(Sym, FnId)>) -> Vec<Offered> {
        let syms = self.syms;
        for tr in self.items.impl_traits(t) {
            if self.impls().trait_args(t, tr).is_some() {
                fns.extend(self.items.t(tr).methods.iter().map(|(n, f)| (*n, *f)));
            }
        }
        let at = self.b.module;
        fns.into_iter()
            .filter_map(|(n, fn_)| {
                let f = self.items.f(fn_);
                let member = decls::Member::Method(fn_, Vec::new(), Vec::new());
                let hidden =
                    decls::hidden_member(self.items, self.names, &member, t, syms.text(n), at);
                (f.self_mode == SelfMode::None && hidden.is_none()).then(|| Offered {
                    name: syms.text(n).to_string(),
                    to: Resolution::Fn {
                        fn_,
                        targs: Vec::new(),
                    },
                    fit: TypeFit::Open,
                })
            })
            .collect()
    }

    /// Every name that could be a member of `rt`: its fields and own methods, the fns of the
    /// traits it has impls of (or a parameter's bounds), the library methods, and the module's
    /// fns with a `self`. Most are not; `member_answer` keeps those that are.
    fn member_names(&self, rt: &Ty) -> Vec<Sym> {
        let more = if let Ty::Param(i) = rt {
            (self.bound_traits(*i).into_iter()).map(|r| r.tr).collect()
        } else {
            self.sticky.dom_rows.iter().map(|im| im.trait_.tr).collect()
        };
        let mut names = views::member_names(self.items, self.methods, rt, more);
        let own = |n: &decls::Named| matches!(n, decls::Named::Fn(f) if self.items.f(*f).self_ty.is_some());
        let module = self.names.names(self.b.module).into_iter();
        names.extend(module.filter(|(_, n)| own(n)).map(|(s, _)| s));
        names
    }

    /// What `recv.n` resolves to on a receiver of type `rt`, in `member_on`'s order: a bound's
    /// fn, then a member the module may name, then an extension fn whose `self` `rt` fits.
    pub(super) fn member_answer(&mut self, rt: &Ty, n: Sym) -> Option<Resolution> {
        let at = Span::new(0, 0);
        let name = Called::made(self.syms, self.syms.text(n), at);
        if let Ty::Param(i) = rt {
            if let Ok(Some((_, fn_))) = self.bound_giving(*i, name, |_| true, at) {
                return Some(Resolution::Method {
                    fn_,
                    targs: Vec::new(),
                });
            }
        } else if let Some(m) = self.member_named(rt, Some(n)) {
            let module = self.b.module;
            if decls::hidden_member(self.items, self.names, &m, rt, name.text, module).is_some() {
                return None;
            }
            return match m {
                decls::Member::Method(fn_, ..) => Some(Resolution::Method {
                    fn_,
                    targs: Vec::new(),
                }),
                decls::Member::Field(index, _) => {
                    let Ty::Struct(struct_, ..) = rt else {
                        return None;
                    };
                    Some(Resolution::Field {
                        struct_: *struct_,
                        index,
                    })
                }
            };
        }
        let decls::Named::Fn(fn_) = self.extension(rt, name)? else {
            return None;
        };
        let fits = self.self_fits(fn_, rt) && self.self_bounds_met(fn_, rt);
        fits.then_some(Resolution::Method {
            fn_,
            targs: Vec::new(),
        })
    }

    /// Fills in, once the body is solved, what `hole` offers and how each offer fits.
    pub(super) fn offer_members(&mut self, hole: &mut MemberHole) {
        hole.recv = self.zonk(&hole.recv);
        hole.want = hole.want.as_ref().map(|t| self.zonk(t));
        hole.offered = match hole.base {
            resolved::MemberBase::Primitive => self.static_fns(&hole.recv, Vec::new()),
            resolved::MemberBase::Struct(d) => {
                // Type.f() looks up a static fn even when the type also names
                // a constructor. Only a domain can be walked through its name.
                let mut offers = if matches!(hole.recv, Ty::Fn(..) | Ty::Clo(_)) {
                    Vec::new()
                } else {
                    self.members_of(&hole.recv)
                };
                offers.extend(self.probe(|c| c.statics_of(d)));
                offers
            }
            resolved::MemberBase::Value => self.members_of(&hole.recv),
        };
        if hole.base != resolved::MemberBase::Value {
            hole.offered.sort_by(|a, b| a.name.cmp(&b.name));
            hole.offered.dedup_by(|a, b| a.name == b.name);
        }
        let want = hole
            .want
            .as_ref()
            .filter(|w| !matches!(w, Ty::Var(_) | Ty::Error(_)));
        if let Some(w) = want {
            for o in hole.offered.iter_mut() {
                o.fit = self.type_fit(&hole.recv, &o.to, w);
            }
        }
    }

    /// How what `recv.name` gives, where it resolves to `to`, meets `want`; leaves no trace.
    pub(super) fn type_fit(&mut self, recv: &Ty, to: &Resolution, want: &Ty) -> TypeFit {
        self.probe(|c| {
            let rt = c.recv_ty(recv);
            let got = c.offered_ty(&rt, to).map(|t| c.zonk(&t));
            match got {
                None | Some(Ty::Var(_) | Ty::Error(_)) => TypeFit::Open,
                Some(t) => match c.fit(&t, want) {
                    Ok(()) => TypeFit::Fits,
                    Err(Clash::AtError(_)) => TypeFit::Open,
                    Err(Clash::Shape) => TypeFit::Clashes,
                },
            }
        })
    }

    /// The type `rt.name` gives where it resolves to `to`: a field's, a variant's enum, or the
    /// result of the fn with its `self` at `rt` and its other generics open. A generator or a
    /// lender gives none: its items reach the caller's code, so its `()` result says nothing.
    fn offered_ty(&mut self, rt: &Ty, to: &Resolution) -> Option<Ty> {
        let fn_ = match to {
            Resolution::Field { index, .. } => return self.field_tys(rt)?.1.get(*index).cloned(),
            Resolution::Variant { enum_, .. } => {
                let targs = self
                    .items
                    .s(*enum_)
                    .generics
                    .iter()
                    .enumerate()
                    .map(|(k, _)| {
                        self.new_ty(
                            VarKind::TypeArg(Generic::Struct(*enum_), k),
                            Span::default(),
                        )
                    })
                    .collect();
                return Some(Ty::Struct(*enum_, targs, Vec::new()));
            }
            Resolution::Method { fn_, .. } | Resolution::Fn { fn_, .. } => *fn_,
            Resolution::Binds(_)
            | Resolution::PerField(_)
            | Resolution::BindsDomain { .. }
            | Resolution::BindsType { .. }
            | Resolution::Var(_)
            | Resolution::Const(_)
            | Resolution::Context(_)
            | Resolution::CtxField { .. }
            | Resolution::TypeValue { .. }
            | Resolution::Type(_)
            | Resolution::Candidates(_)
            | Resolution::Param { .. }
            | Resolution::Error { .. } => return None,
        };
        let f = self.items.f(fn_);
        if f.region.is_some() {
            return None;
        }
        let tys: Vec<Ty> = (0..f.generics.len())
            .map(|k| self.new_ty_at(VarKind::TypeArg(Generic::Fn(fn_), k), f.span.clone()))
            .collect();
        let sub = Subst {
            tys: &tys,
            sets: &[],
        };
        if let Some(s) = &f.self_ty {
            self.guide(&sub.ty(s), rt);
        }
        match sub.ty(&f.ret) {
            Ty::Lends(t) | Ty::Ref(t) | Ty::Lent(t) => Some(*t),
            t => Some(t),
        }
    }

    fn self_bounds_met(&self, fn_: FnId, rt: &Ty) -> bool {
        let f = self.items.f(fn_);
        let Some(Ty::Param(p)) = &f.self_ty else {
            return true;
        };
        let on_self = f.bounds.iter().filter(|(i, _)| i == p);
        let met = |r: &TraitRef| match rt {
            Ty::Param(i) => self.bound_traits(*i).iter().any(|b| b.tr == r.tr),
            other => self.impls().has_impl(other, r.tr),
        };
        on_self.into_iter().all(|(_, r)| met(r))
    }
    /// A receiver holding the error fixes what it lines up with in `self_ty` to the error:
    /// `[nope][0]` reads the error, never an unknown a later member call would guess at.
    pub(super) fn recv_fixes_error(&mut self, recv: &Ty, self_ty: Option<&Ty>, sub: &Subst<'_>) {
        if let Some(st) = self_ty.filter(|_| self.mentions_error(recv)) {
            self.guide(recv, &sub.ty(st));
        }
    }
    /// `Dir4.up`: struct `d`'s const `name`, read.
    pub(super) fn struct_const(
        &mut self,
        d: StructId,
        name: Called<'_>,
        written_targs: &[Ty],
        span: Span,
    ) -> Option<TExpr> {
        let n = self.syms.get(name.text)?;
        let c = *self.items.s(d).consts.get(&n)?;
        self.no_targs(name, written_targs, span);
        self.resolve_member(name, Resolution::Const(c));
        Some(self.const_read(c, span))
    }
    /// `Dir4.up`, `MaxSub.of` or `MaxSub.zero`: struct `d` read as a value through a member
    /// with no `()`. Its const, its static fn as a fn value, or else a self-less `@get` fn of a
    /// trait it implements where it has no member of that name.
    pub(super) fn type_value(
        &mut self,
        d: StructId,
        written: &[next::Type],
        name: Called<'_>,
        written_targs: &[Ty],
        span: Span,
    ) -> Option<TExpr> {
        if let Some(e) = self.struct_const(d, name, written_targs, span) {
            return Some(e);
        }
        if let Some(e) = self.static_fn_value(d, written, name, written_targs, span) {
            return Some(e);
        }
        let methods = &self.items.s(d).methods;
        if super::member::member_of(methods, name).is_some() || self.walks_for(d, name) {
            return None;
        }
        // The type is named only if such a fn answers; else a later reading names it.
        let mut pre = Vec::new();
        let (e, named) = self.trial(|cx| {
            let given = (written.iter().take(cx.items.s(d).generics.len()))
                .map(|t| cx.body_ty_open(t, &[], &mut pre, true))
                .collect::<Vec<_>>();
            let t = Ty::Struct(d, cx.shapes.with_defaults_of(d, &given), Vec::new());
            cx.type_static(t, name, None, span)
        });
        let Some(e) = e else {
            self.discard(named);
            return None;
        };
        self.commit(named);
        self.no_targs(name, written_targs, span);
        Some(super::expr::block(pre, e))
    }
    /// `D.m` for a `@member(m)` struct `t`, named as a value: the domain of them; `D.m(x)`
    /// converts `x` to one (R04.2.5, R04.2.17).
    pub(super) fn member_value(
        &mut self,
        t: Ty,
        name: Called<'_>,
        call: Option<&[super::call::CallArg]>,
        span: Span,
    ) -> TExpr {
        use super::call::{ArgValue, CallArg};
        let e = match call {
            None => self.domain_value(t.clone(), span),
            Some(
                [CallArg {
                    label: None,
                    value: ArgValue::Written(v),
                    ..
                }],
            ) => self.convert(t.clone(), v, span, Origin::Convert),
            Some(args) => {
                let what = self.text(Span::new(span.start, name.span.end));
                let msg = &cpl_diag::msgs::check::WRONG_ARG_COUNT_TAKES_BUT_GIVEN;
                let text = msg.say(&[&what, &"1 value", &args.len()]);
                let said = self.fail(span, Msg::verdict(msg.code(), text));
                Self::error_said(span, said)
            }
        };
        if let (Ty::Struct(id, ..), true) = (&t, name.id.is_some()) {
            self.resolve(name.id, Resolution::Type(TypeRef::Struct(*id)));
        }
        e
    }
}
