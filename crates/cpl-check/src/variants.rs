//! Structs and enums as values: building them, their variants, and `match` (R02.6, R02.7).
use super::call::CallArg;
use super::expr::block;
use super::formal::Formal;
use super::stmt::arm_leaves;
use super::*;
use cpl_base::unbuilt::Unbuilt;
use cpl_items::decls::Role;
use cpl_items::syntax_ref::{ast_at, ast_of};
use cpl_syntax::SyntaxToken;

impl Infer<'_> {
    /// R07.8.1: the postfix materializer uses the same conversion as the
    /// constructor. Lists and fixed arrays use the normal list result and
    /// its checked array coercion.
    pub(super) fn collection_target(&self, f: FnId, want: Option<&Ty>) -> Option<Ty> {
        let to = self.shallow_ref(want?);
        let Ty::Struct(dest, ..) = to else {
            return None;
        };
        if Some(*dest) == self.role_structs.role_struct(Role::List)
            || Some(*dest) == self.array_id()
            || Some(f) != self.rows.role_fn(Role::Materialize)
            || self.optional_of(to).is_some()
        {
            return None;
        }
        Some(to.clone())
    }

    /// `Int` `v` as struct `to`, by the `from_int` fn `f` of its `@role(from_int)` trait `tr`.
    pub(super) fn int_as_struct(
        &mut self,
        v: TExpr,
        (tr, method, f): (TraitId, String, FnId),
        to: Ty,
    ) -> TExpr {
        self.reach(f);
        let r = decls::TraitRef {
            tr,
            args: Vec::new(),
        };
        let at = self.b.item.at(v.span);
        (self.b.close.obligations).push((to.clone(), r.clone(), at, Origin::Bound));
        let ctx = self.trait_ctx(tr, &method);
        from_int_call(r, method, ctx, v, to)
    }
    /// `Int(c)`: `x`, the one argument, converted to core type `n`, whose name `at` writes.
    pub(super) fn core_convert(
        &mut self,
        n: &str,
        x: Option<next::Expr>,
        args: &[CallArg],
        at: cpl_base::ids::NodeId,
        span: Span,
    ) -> TExpr {
        if let Some(p) = cpl_ty::prim::Prim::named(n) {
            self.resolve(
                at,
                Resolution::Type(TypeRef::Core(decls::CoreType::Prim(p))),
            );
        }
        let to = decls::prim_type(n).unwrap_or_else(|| Ty::Error(self.unsaid(span)));
        // `Int(` as typed, or `Int(a, b)`: still the core type, for hover and signature help.
        let Some(x) = x else {
            for a in args {
                self.arg_expr(a, None);
            }
            let said = cpl_diag::msgs::check::CONVERTS_ONE_VALUE.say(&[&n, &args.len()]);
            let said = self.fail(span, Msg::verdict(cpl_diag::codes::WRONG_ARG_COUNT, said));
            return Self::error_said(span, said);
        };
        self.convert(to, &x, span, Origin::Convert)
    }
    /// `T(x)` for a core type or a payload-free enum `T`: `x`'s impl of the `@role(convert)` trait at
    /// `T` (R04.2.28, R02.7); a position's `Int` is its integer.
    pub(super) fn convert(&mut self, to: Ty, x: &next::Expr, span: Span, why: Origin) -> TExpr {
        let v = self.expr(x, None);
        self.convert_value(to, v, span, why)
    }
    /// `T(v)` of a value already checked.
    pub(super) fn convert_value(&mut self, to: Ty, v: TExpr, span: Span, why: Origin) -> TExpr {
        let mk = |kind, ty| TExpr { kind, ty, span };
        let v = self.converted_as(v);
        if to == Ty::Int {
            // Until `Domain` is a trait type parameters meet by bounds, a parameter is a domain.
            let bounded = match self.shallow(&v.ty) {
                Ty::Param(i) => (self.bound_traits(i).iter())
                    .any(|b| Some(b.tr) == self.rows.role_trait(Role::Convert)),
                _ => false,
            };
            if !bounded && matches!(self.shallow_ref(&v.ty), Ty::Dom(_) | Ty::Param(_)) {
                return self.position_int(v);
            }
        }
        if let (Ty::Char, Ty::Dom(i)) = (&to, self.shallow(&v.ty)) {
            if self.sticky.domains[&i].chars {
                let code = self.position_int(v);
                return mk(TK::CharOf(Box::new(code)), Ty::Char);
            }
        }
        let v = match self.shallow(&v.ty) {
            t if t.is_int_range() => self.coerce(v, &Ty::Int, Why::Checked),
            _ => v,
        };
        let conv = self.rows.role_trait(Role::Convert).and_then(|tr| {
            let (m, f) = self.items.t(tr).methods.iter().next()?;
            Some((tr, self.items.text(*m).to_string(), *f))
        });
        let Some((tr, method, f)) = conv else {
            let said = self.fail(span, Unbuilt::ConversionWithoutConvert);
            return mk(TK::Error, Ty::Error(said));
        };
        self.reach(f);
        let r = decls::TraitRef {
            tr,
            args: vec![to.clone()],
        };
        self.trace_bound("bound", &v.ty, &r, "asked");
        self.b
            .close
            .obligations
            .push((v.ty.clone(), r.clone(), self.b.item.at(span), why));
        mk(
            TK::CallTrait {
                ctx: self.trait_ctx(r.tr, &method),
                tr: r,
                method: Sym::of(&method),
                self_ty: Box::new(v.ty.clone()),
                targs: Box::default(),
                sets: Box::default(),
                recv: Some(Box::new(TArg::Value(v))),
                args: Vec::new(),
            },
            to,
        )
    }
    /// An enum whose variants carry nothing: a value is which variant it is.
    pub(super) fn plain_enum(&self, t: &Ty) -> Option<StructId> {
        match self.shallow(t) {
            Ty::Struct(id, ..) => {
                let vs = &self.items.s(id).variants;
                let plain = vs.iter().all(|(_, p)| self.items.s(*p).fields.is_empty());
                (!vs.is_empty() && plain).then_some(id)
            }
            _ => None,
        }
    }
    /// Which variant an enum value is, from 0 in declaration order.
    pub(super) fn enum_tag(&mut self, x: TExpr) -> TExpr {
        let (span, ty) = (x.span, x.ty.clone());
        let tmp = self.temp("$enum", ty.clone());
        let var = TExpr {
            kind: TK::Var(tmp),
            ty,
            span,
        };
        let tag = TExpr {
            kind: TK::Tag(Box::new(var)),
            ty: Ty::Int,
            span,
        };
        TExpr {
            kind: TK::Block(vec![TStmt::Let(tmp, x)], Some(Box::new(tag))),
            ty: Ty::Int,
            span,
        }
    }
    /// `S(args)`: the fields of struct `d` from `args`, given its type and set arguments.
    pub(super) fn construct(
        &mut self,
        d: StructId,
        targs: Vec<Ty>,
        sets: Vec<SetTy>,
        args: &[CallArg],
        span: Span,
        want: Option<&Ty>,
    ) -> TExpr {
        // The expected type fixes what the fields cannot: `let r: (u: V, v: V) = (u: 0, v: 2)`.
        // Only the type arguments: the functions a field can hold are still added by the arguments.
        // Where `?S` is wanted the literal is an `S` made present, so it takes `S`'s fields too.
        let is_d = |cx: &Self, t: &Ty| matches!(cx.shallow(t), Ty::Struct(o, ..) if o == d);
        let want = want.and_then(|w| match is_d(self, w) {
            true => Some(w.clone()),
            false => self.optional_of(w).filter(|t| is_d(self, t)),
        });
        if let Some(w) = want {
            let open = (0..sets.len()).map(|_| self.new_set()).collect();
            self.guide(&Ty::Struct(d, targs.clone(), open), &w);
        }
        let s = self.items.s(d);
        let sub = Subst {
            tys: &targs,
            sets: &sets,
        };
        let generics: Vec<Sym> = (s.generics.iter())
            .map(|g| self.b.env.syms.intern(self.syms, g))
            .collect();
        let named = super::expr::named_params(&generics, &sub);
        let formals: Vec<Formal> = (s.fields.iter().zip(&s.defaults).enumerate())
            .map(|(index, ((n, t), e))| Formal {
                why: Why::Field(d, index),
                names: Some(Resolution::Field { struct_: d, index }),
                label: self.items.text(*n),
                name: self.items.text(*n),
                written: ast_of(self.bodies, s.spelled.get(index).and_then(Option::as_ref)),
                ty: sub.ty(t),
                mutable: false,
                owned: true,
                grows: false,
                named_only: false,
                variadic: false,
                default: (e.as_ref().and_then(|e| ast_at(self.bodies, e)))
                    .map(|e| (e, s.module, s.item.clone(), named.clone(), Some(d))),
            })
            .collect();
        // Field arguments need the constructor's bounds for the same
        // operator and lambda conversions as ordinary call arguments.
        let ty = Ty::Struct(d, targs, sets);
        self.owe_struct_bounds(&ty, false, span);
        // A constructor's parameters are not `mut`, so it lends no index.
        let (mut pre, fields, ..) = self.flat_args(None, args, &formals, span);
        let fields = (fields.into_iter())
            .map(|a| match a {
                TArg::Value(v) | TArg::Mut(v) => v,
            })
            .collect();
        let made = TExpr {
            kind: TK::Struct(fields),
            ty,
            span,
        };
        // `Wrap(xs)` for `struct Wrap(xs: ..): domain Idx = 0..xs.len`: the new value is held, its
        // size read from its fields as the struct's body declares it, and its fresh `Idx` takes
        // those ends, so each value made has its own (R04b.1.7).
        let s = self.items.s(d);
        let made = if s.owned.is_empty() {
            made
        } else {
            let owned = s.owned.clone();
            let (ty, span) = (made.ty.clone(), made.span);
            // Each value's copy of the struct's domains records nothing (editor/resolution.md §4).
            let held = self.in_decl(s.module, s.item.clone(), |cx| {
                let held = cx.temp("$made", ty.clone());
                pre.push(TStmt::Let(held, made));
                let outer = cx.b.env.made.replace(held);
                for (k, c, size) in owned {
                    cx.set_owned_ends(k, c, &size, &ty, &mut pre);
                }
                cx.b.env.made = outer;
                held
            });
            TExpr {
                kind: TK::Var(held),
                ty,
                span,
            }
        };
        let made = block(pre, made);
        self.sampled(made)
    }

    /// `e with f: v` and `(..e, f: v)`: a copy of `e` with those fields replaced (R02.5.3). `e`
    /// is read once and the new values in the order written; each other field is read from `e`,
    /// so its heap fields move (R12.11.4).
    /// `(to: x, ..r without (u, v))`: a call of the member of its form's trait that makes the
    /// rest, met by each record with those fields (R08.4.1).
    pub(super) fn without(
        &mut self,
        prefix: &[next::RecordField],
        rest: &next::RecordRest,
        want: Option<&Ty>,
        span: Span,
    ) -> TExpr {
        let Some(base) = rest.expr() else {
            return self.unread(span);
        };
        let fields: Vec<(SyntaxToken, Option<next::Expr>)> = (prefix.iter())
            .filter_map(|f| Some((f.name()?, f.value())))
            .collect();
        let text =
            |ts: &mut dyn Iterator<Item = &SyntaxToken>| ts.map(|t| t.text().to_string()).collect();
        let form = (
            text(&mut fields.iter().map(|(n, _)| n)),
            text(&mut rest.removed().iter()),
        );
        let args: Vec<CallArg> = (fields.into_iter())
            .map(|(n, value)| {
                let at = value.as_ref().map_or_else(|| n.span(), |v| self.at(v));
                CallArg::labelled(Some(n.text().to_string()), value, at)
            })
            .collect();
        let name = cpl_items::records::without_member(&form);
        let name = super::member::Called::made(self.syms, &name, span);
        self.member(&base, name, Some(&args), span, want, &[])
    }

    /// `(..r, u: x, w: y)` of an `r: R` with a row bound: `r.with(u)(x).with(w)(y)`, each a
    /// member of the row's trait, which every record with those fields meets (R08.4.1).
    fn row_update(&mut self, mut r: TExpr, updates: &[next::RecordField], span: Span) -> TExpr {
        let ty = r.ty.clone();
        for f in updates {
            let Some(n) = f.name() else { continue };
            let at = f.value().as_ref().map_or_else(|| n.span(), |v| self.at(v));
            let args = [CallArg::labelled(None, f.value(), at)];
            let name = cpl_items::records::update_member(n.text());
            let name = super::member::Called::made(self.syms, &name, n.span());
            r = self.member_on(r, name, Some(&args), span, Some(&ty), &[]);
        }
        r
    }

    pub(super) fn record_update(
        &mut self,
        base: &next::Expr,
        updates: &[next::RecordField],
        span: Span,
    ) -> TExpr {
        let b = self.expr(base, None);
        if self.shallow(&b.ty).is_error() {
            return Self::error_said(span, self.error_of(&b.ty, span));
        }
        if let Ty::Param(_) = self.shallow_ref(&b.ty) {
            return self.row_update(b, updates, span);
        }
        let Some((s, tys)) = self.field_tys(&b.ty) else {
            let code = cpl_diag::codes::TYPE_MISMATCH;
            let t = self.show(&b.ty);
            let said = self.fail(
                span,
                Msg::verdict(code, format!("`with` updates a struct, not a `{t}`")),
            );
            return Self::error_said(span, said);
        };
        let names = self.field_names(s);
        let ty = b.ty.clone();
        let (mut pre, read) = self.held(b);
        let mut given: Vec<Option<TExpr>> = vec![None; names.len()];
        for f in updates {
            let Some(n) = f.name() else { continue };
            let Some(k) = names.iter().position(|m| *m == n.text()) else {
                let code = cpl_diag::codes::UNKNOWN_FIELD;
                let t = self.show(&ty);
                self.err(
                    n.span(),
                    Msg::verdict(code, format!("`{t}` has no field `{}`", n.text())),
                );
                continue;
            };
            // `f:` alone is `f: f`.
            let v = match f.value() {
                Some(e) => self.expr_for(&e, Some(Want::new(&tys[k], Why::Field(s, k)))),
                None => self.name(n.text(), n.span(), n.id()),
            };
            let v = self.coerce(v, &tys[k], Why::Field(s, k));
            let tmp = self.temp("$with", tys[k].clone());
            pre.push(TStmt::Let(tmp, v));
            let v = TExpr {
                kind: TK::Var(tmp),
                ty: tys[k].clone(),
                span,
            };
            if given[k].replace(v).is_some() {
                let code = cpl_diag::codes::DUPLICATE_DEFINITION;
                self.err(
                    n.span(),
                    Msg::verdict(code, format!("field `{}` is given twice", n.text())),
                );
            }
        }
        let fields = (given.into_iter().zip(tys).enumerate())
            .map(|(k, (v, t))| {
                v.unwrap_or_else(|| TExpr {
                    kind: TK::Field(Box::new(read.clone()), k),
                    ty: t,
                    span,
                })
            })
            .collect();
        block(
            pre,
            TExpr {
                kind: TK::Struct(fields),
                ty,
                span,
            },
        )
    }

    /// Variant `i` of enum `e`, its payload built from `args` (R02.7.1).
    pub(super) fn variant(
        &mut self,
        e: StructId,
        i: usize,
        mut targs: Vec<Ty>,
        args: &[CallArg],
        span: Span,
    ) -> TExpr {
        let s = self.items.s(e);
        let fresh = s.generics.len().saturating_sub(targs.len());
        let at = targs.len();
        targs.extend(
            (0..fresh).map(|k| self.new_ty(VarKind::TypeArg(Generic::Struct(e), at + k), span)),
        );
        let p = s.variants[i].1;
        if self.items.s(p).n_sets > 0 {
            self.err(span, Unbuilt::FnValueInVariant);
        }
        let payload = self.construct(p, targs.clone(), Vec::new(), args, span, None);
        TExpr {
            kind: TK::Variant(i, Box::new(payload)),
            ty: Ty::Struct(e, targs, Vec::new()),
            span,
        }
    }

    /// A bare variant name `n` as a value: the expected enum's variant, or else the variant of the
    /// one enum in scope that has it, where nothing else takes the name (R02.7.1).
    pub(super) fn bare_variant(&self, n: &str, want: Option<&Ty>) -> Option<(StructId, usize)> {
        self.expected_variant(n, want)
            .or_else(|| self.scoped_variant(n))
    }
    fn nearer(&self, n: &str) -> bool {
        !n.starts_with(|c: char| c.is_ascii_uppercase())
            || self.lookup(n).is_some()
            || self.itself(n).is_some()
            || self.self_field(n).is_some()
    }
    pub(super) fn expected_variant(&self, n: &str, want: Option<&Ty>) -> Option<(StructId, usize)> {
        let Some(Ty::Struct(e, ..)) = want.map(|t| self.shallow(t)) else {
            return None;
        };
        let i = self.variant_named(e, n)?;
        (!self.nearer(n)).then_some((e, i))
    }
    /// Enum `e`'s variant spelled `n` in another case: `Path` for `path`.
    pub(super) fn variant_in_case(&self, e: StructId, n: &str) -> Option<String> {
        let names = self.shapes.variants(e).into_iter();
        let mut names = names.map(|v| self.shapes.text(v).to_string());
        names.find(|v| v != n && v.eq_ignore_ascii_case(n))
    }
    pub(super) fn scoped_variant(&self, n: &str) -> Option<(StructId, usize)> {
        if self.nearer(n) || self.domain_ty(n).is_some() {
            return None;
        }
        let name = self.syms.get(n)?;
        cpl_items::views::bare_variant(self.names, self.shapes, self.b.module, name)
    }

    /// `match x: arms`: the first arm whose pattern `x` matches and whose guard holds, with the
    /// names it binds in scope; every value is met by an arm (R02.7.2, R02.7.4, R01.10).
    pub(super) fn match_(&mut self, m: &next::MatchExpr, want: Option<Want>, span: Span) -> TExpr {
        use super::pattern::Space;
        let mk = |kind, ty| TExpr { kind, ty, span };
        let Some(scrut) = m.scrutinee() else {
            return self.unread(span);
        };
        let x = self.expr(&scrut, None);
        let xt = self.shallow(&x.ty);
        self.b.env.scopes.push(HashMap::new());
        let (stmts, whole) = self.held(x);
        // A value of no known type has no arms to count.
        let known = !matches!(xt, Ty::Error(_) | Ty::Var(_));
        let mut counted = known;
        let mut ty = want.map(|w| (w.ty.clone(), w.why));
        let was_joining = self.b.mode.joining;
        let mut rows: Vec<Vec<Space>> = Vec::new();
        let mut built: Vec<(Option<TExpr>, bool, TExpr)> = Vec::new();
        for arm in m.arms() {
            let (Some(pat), Some(arm_body)) = (arm.pattern(), arm.body()) else {
                continue;
            };
            // Once a joined arm gives the match its type, the arms after it join into it.
            self.with_mode(
                self.join_mode(was_joining || (want.is_none() && ty.is_some())),
                |cx| {
                    cx.b.env.scopes.push(HashMap::new());
                    let mut binds = pattern::Binds::default();
                    let test = cx.refute(&pat, &whole, false, &mut binds);
                    // A pattern in error says nothing of which values the arms meet.
                    counted &= binds.flaw.is_none();
                    let space = cx.space(&pat, &xt);
                    if known {
                        cx.reached(&rows, &space, &xt, cx.at(&pat));
                    }
                    let guard = arm.guard().map(|g| cx.bool_cond(&g));
                    let body =
                        cx.arm_body(&arm_body, ty.as_ref().map(|(t, why)| Want::new(t, *why)));
                    cx.close_scope(cx.at(&arm));
                    // An arm that leaves gives no value, so it says nothing of the match's type.
                    let body = match &ty {
                        _ if arm_leaves(&arm_body, &|n| cx.traps(n)) => body,
                        Some((t, why)) if cx.shallow(t) != Ty::Unit => cx.coerce(body, t, *why),
                        Some(_) => body,
                        // With no expected type, the arms meet in a type of their own, as an `if`'s do.
                        None => {
                            let j = cx.join_ty(&body.ty.clone());
                            let why = Why::Branch(body.span);
                            ty = Some((j.clone(), why));
                            if cx.shallow(&j) != Ty::Unit {
                                cx.with_mode(cx.join_mode(true), |cx| cx.coerce(body, &j, why))
                            } else {
                                body
                            }
                        }
                    };
                    let bt = body.ty.clone();
                    // A guard sees the names, so they are bound before it, in the test.
                    built.push(match guard {
                        None => {
                            rows.push(vec![space]);
                            (
                                test,
                                binds.binds_in_test,
                                mk(TK::Block(binds.lets, Some(Box::new(body))), bt),
                            )
                        }
                        Some(g) => {
                            let g = mk(TK::Block(binds.lets, Some(Box::new(g))), Ty::Bool);
                            (Self::both(test, Some(g)), true, body)
                        }
                    });
                },
            );
        }
        let ty = ty.map_or(Ty::Unit, |(t, _)| t);
        let missing = counted
            .then(|| self.useful(&rows, &[Space::Any], &[Some(xt.clone())]))
            .flatten();
        let mut tail = match missing {
            Some(w) => {
                let w = self.show_space(&w[0], &xt);
                let code = cpl_diag::codes::NON_EXHAUSTIVE_MATCH;
                self.err(span, Msg::verdict(code, format!("`match` misses {w}")));
                mk(TK::Error, ty.clone())
            }
            // Every value is met, so omit the last test unless it binds or guards.
            None => match built.pop() {
                Some((_, false, body)) => body,
                Some((test, true, body)) => {
                    let test = test.unwrap_or_else(|| mk(TK::Bool(true), Ty::Bool));
                    let none = mk(TK::Error, ty.clone());
                    mk(
                        TK::If(Box::new(test), Box::new(body), Box::new(none)),
                        ty.clone(),
                    )
                }
                None => mk(TK::Error, ty.clone()),
            },
        };
        for (test, _, body) in built.into_iter().rev() {
            tail = match test {
                Some(t) => mk(
                    TK::If(Box::new(t), Box::new(body), Box::new(tail)),
                    ty.clone(),
                ),
                None => body,
            };
        }
        self.b.env.scopes.pop();
        mk(TK::Block(stmts, Some(Box::new(tail))), ty)
    }

    /// An arm whose pattern meets only values the arms before it met never runs.
    fn reached(&mut self, rows: &[Vec<pattern::Space>], space: &pattern::Space, xt: &Ty, at: Span) {
        let tys = [Some(xt.clone())];
        if self
            .useful(rows, std::slice::from_ref(space), &tys)
            .is_none()
        {
            let code = cpl_diag::codes::UNREACHABLE_ARM;
            let say = "this arm never runs: the arms before it match everything it does";
            self.err(at, Msg::verdict(code, say));
        }
    }

    /// Sets the ends of one of a new value's own domains from its fields (R04b.1.7).
    fn set_owned_ends(
        &mut self,
        k: usize,
        c: Ty,
        size: &cpl_base::ids::NodeRef,
        ty: &Ty,
        pre: &mut Vec<TStmt>,
    ) {
        let Some(size) = ast_at::<next::Expr>(self.bodies, size) else {
            return;
        };
        let (at, size) = (self.at(&size), &size);
        let ends = match size {
            next::Expr::Range(r) if r.step().is_none() && r.walk().is_none() => r
                .lo()
                .zip(r.hi())
                .map(|(lo, hi)| (lo, hi, r.is_inclusive())),
            _ => None,
        };
        let Some((lo, hi, inclusive)) = ends else {
            self.err(
                at,
                Unbuilt::DomainKind {
                    kind: crate::kind_name(size),
                },
            );
            return;
        };
        let (lo, end, ..) = self.domain_ends(&lo, &hi, inclusive);
        let lo = self.hold(lo, "$lo", pre);
        let Ty::Dom(i) = c.clone() else {
            return;
        };
        self.load_fresh(&[&i]);
        let var = |r| TExpr {
            kind: TK::Var(r),
            ty: Ty::Int,
            span: at,
        };
        let (to_lo, to_len) = (self.sticky.domains[&i].lo, self.sticky.domains[&i].len);
        let len = TExpr {
            kind: TK::Bin(BinOp::Sub, Box::new(end), Box::new(lo.clone())),
            ty: Ty::Int,
            span: at,
        };
        pre.push(TStmt::Assign(var(to_lo), lo));
        pre.push(TStmt::Assign(var(to_len), len));
        if let Ty::Struct(_, targs, _) = ty {
            if let Some(t) = targs.get(k) {
                self.guide(t, &c);
            }
        }
    }
}

/// The `@role(from_int)` trait and its fn, when struct `t` has an impl of it.
pub(super) fn int_conversion(
    rows: &dyn views::RoleRows,
    impls: Impls,
    t: &Ty,
) -> Option<(TraitId, String, FnId)> {
    let tr = rows.role_trait(Role::FromInt)?;
    let own = |im: &decls::ImplDecl| !im.blanket() && impls.fits_impl(im, t).is_some();
    if !matches!(t, Ty::Struct(..)) || !impls.impls_fitting(tr, t).any(own) {
        return None;
    }
    let (m, f) = impls.items.t(tr).methods.iter().next()?;
    Some((tr, impls.items.text(*m).to_string(), *f))
}

/// `to`'s `from_int` of `Int` value `v`, the call of trait `r`'s fn `method` in copy `ctx`.
pub(super) fn from_int_call(
    r: decls::TraitRef,
    method: String,
    ctx: u64,
    v: TExpr,
    to: Ty,
) -> TExpr {
    TExpr {
        span: v.span,
        kind: TK::CallTrait {
            ctx,
            tr: r,
            method: Sym::of(&method),
            self_ty: Box::new(to.clone()),
            targs: Box::default(),
            sets: Box::default(),
            recv: None,
            args: vec![TArg::Value(v)],
        },
        ty: to,
    }
}
