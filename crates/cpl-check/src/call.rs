//! A call of a name: a fn, a type's constructor, a conversion, or an alias of a type (R02.6.3).
use super::expr::{block, pure};
use super::formal::{Formal, Rejected};
use super::pair::lent_index;
use super::*;
use cpl_base::ids::NodeId;
use cpl_base::unbuilt::Unbuilt;
use cpl_items::decls::Role;
use cpl_syntax::grammar::Decorator;
use cpl_syntax::TokenKind;
use cpl_ty::ty::Cause;
use std::collections::BTreeSet;

mod arg;
pub(super) use arg::{ArgValue, CallArg};

impl Infer<'_> {
    /// `T(x)` read as `x`'s conversion to `T`, where `T`'s `new` takes nothing.
    fn convert_ctor(
        &mut self,
        d: StructId,
        mut targs: Vec<Ty>,
        arg: &CallArg,
        at: Option<NodeId>,
        span: Span,
    ) -> TExpr {
        if let Some(at) = at {
            self.resolve(at, Resolution::Type(TypeRef::Struct(d)));
        }
        let (n, m) = (self.items.s(d).generics.len(), self.items.s(d).n_sets);
        while targs.len() < n {
            targs.push(self.new_ty(VarKind::TypeArg(Generic::Struct(d), targs.len()), span));
        }
        let sets = (0..m).map(|_| self.new_set()).collect();
        let v = self.arg_expr(arg, None);
        self.convert_value(Ty::Struct(d, targs, sets), v, span, Origin::Construct)
    }
    /// The value an argument gives; one the parser found missing is already its error.
    pub(super) fn arg_expr(&mut self, a: &CallArg, want: Option<&Ty>) -> TExpr {
        match &a.value {
            ArgValue::Written(x) => self.expr(x, want),
            ArgValue::Checked(v) => (**v).clone(),
            ArgValue::Punned => self.punned(a, want),
            ArgValue::Missing => self.unread(a.at),
        }
    }
    /// A call of a declared fn or struct, with the type arguments written at the call.
    pub(super) fn call_named(
        &mut self,
        callee: CalleeName<'_>,
        written: &[next::Type],
        args: &[CallArg],
        span: Span,
        want: Option<&Ty>,
    ) -> TExpr {
        let n = callee.name;
        // `Z(10)` of `type Z = Mod(p)`: a call of the struct that statement made (R03.5.1).
        let made = self.made_type(n);
        let Some(named) = (self.named(self.b.module, n)).or(match made {
            Some(Ty::Struct(d, ..)) => Some(Named::Struct(d)),
            _ => None,
        }) else {
            let said = self.fail(
                span,
                Msg::internal(format!(
                    "`{n}` is called as declared, but its module's scope has no `{n}`"
                )),
            );
            return Self::error_said(span, said);
        };
        self.call_of(callee, named, written, args, span, want)
    }
    /// Each call zonked that took a `@reject`ed default where each `when` type is the one named:
    /// that error, at the call (R06.4.17).
    /// One the enclosing fn's type parameters leave open is that fn's requirement, answered.
    pub(super) fn rejected_defaults(&mut self) -> Vec<Requirement> {
        let mut out = Vec::new();
        let mut taken = std::mem::take(&mut self.b.rejects);
        taken.dedup_by(|a, b| a.0 == b.0);
        for (at, r) in taken {
            let when: Vec<(Ty, Ty)> = (r.when.iter())
                .map(|(t, is)| (self.zonk(t), is.clone()))
                .collect();
            match rejects(&when) {
                Some(true) => self.sink.say(Msg::at(at, Msg::verdict(r.code, r.text))),
                Some(false) => {}
                None => {
                    if self.b.decl.is_some() {
                        let r = Requirement::Rejected {
                            when,
                            code: r.code,
                            text: r.text,
                            origin: at,
                        };
                        if !out.contains(&r) {
                            out.push(r);
                        }
                    }
                }
            }
        }
        out
    }
    /// A bare name of overloaded fns as a value (R06.1.6): the one form whose count of
    /// positional parameters the wanted fn type takes, else an error naming the forms. `None`
    /// for a name of one form.
    pub(super) fn overloaded_value(
        &mut self,
        n: &str,
        want: Option<&Ty>,
        span: Span,
    ) -> Option<TExpr> {
        let first = self.fn_named(self.b.module, n)?;
        let rest = self.facts.overloads(first);
        if rest.is_empty() {
            return None;
        }
        let forms: Vec<FnId> = std::iter::once(first).chain(rest.iter().copied()).collect();
        let arity = match want.map(|w| self.shallow(w)) {
            Some(Ty::Fn(ps, ..)) => Some(ps.len()),
            _ => None,
        };
        let fits: Vec<FnId> = (forms.iter().copied())
            .filter(|&f| {
                let fd = self.items.f(f);
                let own = usize::from(fd.self_ty.is_some() && fd.self_mode != SelfMode::None);
                decls::required_labels(self.items, f).is_empty()
                    && (arity.and_then(|k| k.checked_sub(own)))
                        .is_some_and(|k| decls::takes_positional(fd, k))
            })
            .collect();
        if let [f] = fits[..] {
            let f = self.fnref(f, Vec::new(), Vec::new(), span);
            return Some(self.fn_item_value(f, span));
        }
        let shown: Vec<String> = (forms.iter())
            .map(|&f| {
                let ps: Vec<&str> = (self.items.f(f).params.iter())
                    .map(|p| p.name.as_str())
                    .collect();
                format!("`{n}({})`", ps.join(", "))
            })
            .collect();
        let text = format!("`{n}` names {} fns: {}", forms.len(), shown.join(", "));
        let help = format!("say which by the fn type it goes to: `let f: (Int, Int) -> Int = {n}`");
        let msg = Msg::verdict(cpl_diag::codes::AMBIGUOUS_METHOD, text);
        let said = self.fail_help(span, msg, Some(help));
        Some(Self::error_said(span, said))
    }
    /// The overload of `first`'s name the labels `args` give pick, or else E0310 (R06.1.6), with
    /// every fn of the name as what the callee written at `at` names.
    pub(super) fn overload_for(
        &mut self,
        first: FnId,
        args: &[CallArg],
        by_name: bool,
        span: Span,
        at: Option<NodeId>,
    ) -> Result<FnId, Cause> {
        let given: Vec<&str> = (args.iter()).filter_map(|a| a.label.as_deref()).collect();
        let positional = args.iter().filter(|a| a.label.is_none()).count();
        let call = (positional, by_name);
        let found = decls::overload(self.items, self.facts, first, &given, call, self.log);
        let Some(found) = found else {
            let labels: Vec<String> = given.iter().map(|l| format!("`{l}:`")).collect();
            let text = format!(
                "no `fn {}` takes {}",
                self.items.f(first).name,
                labels.join(" and ")
            );
            let mut msg = Msg::verdict(cpl_diag::codes::UNKNOWN_ARG_NAME, text);
            let (help, fix) = self.label_habit(first, args, call).unzip();
            msg.help = help;
            msg.fixes.extend(fix);
            let said = self.fail(span, msg);
            self.resolve_candidates(at, first);
            return Err(said);
        };
        Ok(found)
    }
    /// A call of `named`, which the call writes as `n`.
    pub(super) fn call_of(
        &mut self,
        mut callee: CalleeName<'_>,
        mut named: Named,
        written: &[next::Type],
        args: &[CallArg],
        span: Span,
        want: Option<&Ty>,
    ) -> TExpr {
        let n = callee.name;
        let mk = |kind, ty| TExpr { kind, ty, span };
        if let Named::Fn(first) = named {
            match self.overload_for(first, args, true, span, callee.id) {
                Ok(f) => named = Named::Fn(f),
                Err(said) => return Self::error_said(span, said),
            }
        }
        // `Pair<A, B>(..)`: the struct of that name with as many parameters (R02.11.4).
        if let Named::Struct(d) = named {
            named = Named::Struct(self.shapes.by_arity(d, written.len()));
        }
        let mut pre = Vec::new();
        let mut given: Vec<Ty> = written
            .iter()
            .map(|t| self.body_ty_open(t, &[], &mut pre, true))
            .collect();
        // `Z(10)`: the type arguments `type Z = Mod(p)` made, its fresh domains (R03.5.1).
        if let (Named::Struct(d), []) = (named, written) {
            match self.made_type(n) {
                Some(Ty::Struct(m, made, _)) if m == d => given = made,
                _ => {}
            }
        }
        if let Named::Struct(d) = named {
            for m in decls::targ_kinds(n, self.shapes.value_params(d), &given) {
                self.err(span, m);
            }
        }
        // `type Z = Mod<7>`: `Z(x)` is a call of the type the alias names, as `Mod<7>(x)` is.
        if let Named::Alias(id) = named {
            self.resolve_alias(callee.id.take(), id);
            // A parameter not written is inferred, as a struct's is: `AliasBox(42)`.
            let missing = (self.tables.alias(id).generics.len()).saturating_sub(written.len());
            let mut targs = given.clone();
            targs.extend(self.new_targs(Generic::Alias(id), written.len(), missing, span));
            let scoped = |n: &str| self.owned_named(n);
            let at = decls::BodyScope {
                tables: self.tables,
                names: self.names,
                syms: &self.b.syms.over(self.syms),
                m: self.b.module,
                generics: &self.b.generics,
                doms: self.b_doms(),
                scoped: &scoped,
                item: self.b.item.clone(),
                seen: false,
            };
            let (t, errs) = decls::alias_type(&at, id, targs);
            for e in errs {
                self.err(span, e);
            }
            match self.fresh_sets(&t) {
                Ty::Struct(d, targs, _) => {
                    named = Named::Struct(d);
                    given = targs;
                }
                e @ Ty::Error(_) => return mk(TK::Error, e),
                to if matches!(args, [a] if a.label.is_none()) && decls::prim_type(n).is_none() => {
                    let v = self.arg_expr(&args[0], None);
                    let v = self.convert_value(to, v, span, Origin::Convert);
                    return block(pre, v);
                }
                _ => {}
            }
        }
        let takes = match named {
            Named::Fn(d) => self.items.f(d).generics.len(),
            Named::Struct(d) => self.items.s(d).generics.len(),
            _ => 0,
        };
        if given.len() > takes {
            self.err(
                span,
                Msg::verdict(
                    cpl_diag::codes::WRONG_ARG_COUNT,
                    format!("`{n}` takes {takes} type arguments, found {}", given.len()),
                ),
            );
        }
        given.truncate(takes);
        if let Named::Struct(d) = named {
            given = self.shapes.with_defaults_of(d, &given);
        }
        let ranged = match named {
            Named::Fn(d) => self.ranged_targ(d, &mut given),
            _ => None,
        };
        let ctor = match named {
            Named::Struct(d) => self.items.s(d).ctor.filter(|_| !match self
                .b
                .decl
                .and_then(|f| self.items.f(f).owner)
            {
                Some(decls::Owner::Struct(o)) => o == d,
                Some(decls::Owner::Impl(i)) => {
                    let im = self.items.imp(i);
                    im.derived && matches!(im.for_, Ty::Struct(o, ..) if o == d)
                }
                _ => false,
            }),
            _ => None,
        };
        if let (Some(at), Named::Struct(d), None) = (callee.id, named, ctor) {
            self.resolve(at, Resolution::Type(TypeRef::Struct(d)));
        }
        let v = match (ctor, named) {
            // `List(s)`: with no form of `new` taking one positional argument (R06.1.6), `T(x)`
            // is `x`'s conversion to `T`, by its impl of the `@role(convert)` trait (R07.8.1,
            // R04.2.28).
            (Some(new), Named::Struct(d))
                if matches!(args, [a] if a.label.is_none())
                    && decls::overload(self.items, self.facts, new, &[], (1, false), self.log)
                        .is_none_or(|f| self.items.f(f).params.is_empty()) =>
            {
                self.convert_ctor(d, given, &args[0], callee.id, span)
            }
            // R02.6.3: outside its own body, `T(args)` calls `T`'s static `new` when it has one.
            (Some(first), _) => {
                let new = match self.overload_for(first, args, false, span, callee.id) {
                    Ok(f) => f,
                    Err(said) => return Self::error_said(span, said),
                };
                let f = self.fnref(new, given, Vec::new(), span);
                if let Some(at) = callee.id {
                    let targs = f.targs.clone();
                    self.resolve(at, Resolution::Fn { fn_: new, targs });
                }
                self.call_fn(f, None, args, span, want)
            }
            (None, Named::Fn(d)) => {
                let f = self.fnref(d, given, Vec::new(), span);
                if let Some(at) = callee.id {
                    let targs = f.targs.clone();
                    self.resolve(at, Resolution::Fn { fn_: d, targs });
                }
                let fd = self.items.f(d);
                let tests;
                let args = match tests_form(fd, args) {
                    Some(t) => {
                        tests = self.tests_args(&f, fd, t, span);
                        &tests[..]
                    }
                    None => args,
                };
                // A free fn's `self` is its first argument when called by name (R08.1.4).
                let first = args.first().filter(|a| a.label.is_none());
                match (fd.owner, fd.self_ty.clone(), first) {
                    (None, Some(st), Some(a)) if fd.self_mode != SelfMode::None => {
                        let sub = Subst {
                            tys: &f.targs,
                            sets: &f.sets,
                        };
                        let st = sub.ty(&st);
                        let st = self.fresh_sets(&st);
                        let e = self.arg_expr(a, Some(&st));
                        let e = self.coerce_recv(d, e, &st, false);
                        let recv = self.recv_arg(d, e, span);
                        self.call_fn(f, Some(recv), &args[1..], span, want)
                    }
                    _ => self.call_fn(f, None, args, span, want),
                }
            }
            (None, Named::Struct(d))
                if self
                    .plain_enum(&Ty::Struct(d, Vec::new(), Vec::new()))
                    .is_some()
                    && self.items.s(d).generics.is_empty()
                    && matches!(args, [a] if a.label.is_none()) =>
            {
                let v = self.arg_expr(&args[0], None);
                self.convert_value(
                    Ty::Struct(d, Vec::new(), Vec::new()),
                    v,
                    span,
                    Origin::Convert,
                )
            }
            (None, Named::Struct(d)) => {
                let s = self.items.s(d);
                let fresh = s.generics.len() - given.len();
                let mut targs = given;
                targs.extend(self.new_targs(Generic::Struct(d), targs.len(), fresh, span));
                let sets: Vec<SetTy> = (0..s.n_sets).map(|_| self.new_set()).collect();
                match self.fields_ctor(d, &targs, args, span) {
                    Some((lets, parts)) => {
                        let e = self.construct(d, targs, sets, &parts, span, want);
                        let ty = e.ty.clone();
                        let kind = TK::Block(lets, Some(Box::new(e)));
                        TExpr { kind, ty, span }
                    }
                    None => self.construct(d, targs, sets, args, span, want),
                }
            }
            (None, Named::Alias(_)) => {
                let name = n.to_string();
                let said = self.fail(span, Unbuilt::AliasCall { name });
                mk(TK::Error, Ty::Error(said))
            }
            _ => {
                let said = self.fail(
                    span,
                    Msg::verdict(
                        cpl_diag::codes::NOT_CALLABLE,
                        format!("`{n}` cannot be called"),
                    ),
                );
                mk(TK::Error, Ty::Error(said))
            }
        };
        let v = self.held_to(v, ranged);
        if pre.is_empty() {
            v
        } else {
            let ty = v.ty.clone();
            mk(TK::Block(pre, Some(Box::new(v))), ty)
        }
    }
    /// The receiver of a method that changes it, lent `mut`: never a `let` binding (R05.4.2).
    pub(super) fn mut_recv(&mut self, recv: TExpr, span: Span) -> TArg {
        let cannot = ", so it cannot be lent `mut`";
        if let Some(msg) = self.fixed_root(&recv, cpl_diag::codes::MUT_OF_IMMUTABLE, cannot) {
            self.err(span, msg);
        }
        TArg::Mut(recv)
    }
    /// How a method takes its receiver: a `mut self` (or a cache it fills) needs a place.
    pub(super) fn recv_arg(&mut self, m: FnId, recv: TExpr, span: Span) -> TArg {
        let place = super::cell::named_place(&recv);
        if self.items.f(m).self_mode == SelfMode::Mut {
            if !place && !self.is_error(&recv.ty) {
                self.err(
                    span,
                    Msg::verdict(
                        cpl_diag::codes::MUT_OF_IMMUTABLE,
                        "a `mut self` method needs a place",
                    ),
                );
            }
            self.mut_recv(recv, span)
        } else if self.facts.writes_cache(m) && place {
            TArg::Mut(recv)
        } else {
            TArg::Value(recv)
        }
    }
    /// `@same_keys`: arrays over two different domains are not paired by position (R04b.1.3).
    fn same_keys(&mut self, args: &[TArg], span: Span) {
        let mut first: Option<crate::DomId> = None;
        for a in args {
            let (TArg::Value(e) | TArg::Mut(e)) = a;
            let Ty::Struct(d, ts, _) = self.shallow(&e.ty) else {
                continue;
            };
            let index = (Some(d) == self.array_id()).then(|| self.shallow(&ts[0]));
            let Some(Ty::Dom(i)) = index else {
                continue;
            };
            match first.clone() {
                None => first = Some(i),
                Some(f) if self.domains[&f].name != self.domains[&i].name || f != i => {
                    let (a, b) = (self.domains[&f].shown(), self.domains[&i].shown());
                    self.err(
                        span,
                        Msg::verdict(cpl_diag::codes::WRONG_DOMAIN, format!("an array over `{b}` is paired with one over `{a}`: their positions are unrelated")),
                    );
                    return;
                }
                Some(_) => {}
            }
        }
    }
    pub(super) fn call_fn(
        &mut self,
        f: FnRef,
        recv: Option<TArg>,
        args: &[CallArg],
        span: Span,
        want: Option<&Ty>,
    ) -> TExpr {
        let (f, recv) = self.place_form(f, recv, span);
        let f = self.shaped(f, args);
        let fd = self.items.f(f.decl);
        // A call of a fn refused as declared is downstream of that refusal: it is the error.
        if self.facts.refused(f.decl) {
            return Self::error_said(span, self.refused_said(f.decl));
        }
        let sub = Subst {
            tys: &f.targs,
            sets: &f.sets,
        };
        // The expected type fixes type arguments the arguments cannot: `let xs: List<Int> = List.new()`.
        let ty = self.ret_ty(&f);
        if let Some(w) = want {
            let orig = self.shallow(w);
            // A slot of a range with ends known as the program runs, alone or a tuple's part,
            // takes an `Int` and checks it as it is stored (R03.1.4); one with constant ends is
            // the type argument (`ranged_targ`).
            let made = super::unify::made_param(fd).is_some();
            let w = (made && self.runtime_ranged(w))
                .then(|| self.int_parts(w))
                .flatten()
                .unwrap_or_else(|| w.clone());
            let lifts = self.lifts_after(&w, fd);
            match self.shallow(&w) {
                Ty::Struct(..) | Ty::Raw(_)
                    if !lifts && matches!(fd.ret, Ty::Struct(..) | Ty::Param(_) | Ty::Raw(_)) =>
                {
                    self.guide(&ty, &w);
                }
                Ty::Range(..) if made => {
                    self.guide(&ty, &w);
                }
                _ if orig.is_int_range() && matches!(fd.ret, Ty::Param(_)) => {
                    self.guide(&ty, &Ty::Int);
                }
                _ => {}
            }
        }
        let mut formals = self.formals(&sub, f.decl, fd);
        for p in &mut formals {
            p.ty = self.fresh_sets(&p.ty);
        }
        // A `for` walks this call, never one in its arguments: `zip(g(), w)` holds `g()`.
        let walked = std::mem::take(&mut self.b.mode.allow_region);
        let held = fd.region.is_some() && !walked;
        let unbuilt = held
            && (fd.region.as_ref().is_some_and(|r| r.0)
                || self.role_structs.role_struct(Role::Recipe).is_none());
        let refused = unbuilt.then(|| {
            let name = fd.name.clone();
            self.fail(span, Unbuilt::GeneratorAsValue { name })
        });
        if let Some(decls::Owner::Struct(s)) = fd.owner {
            if self.shapes.struct_defaults(s).is_some() {
                self.b.defaulted.push((s, f.targs.clone()));
            }
        }
        self.oblige(&f, span);
        self.solve();
        let (doms, mut pre, args, lends, said) = self.args_of(fd, args, &formals, span);
        // A call its arguments do not fit was diagnosed there, and one not built is refused:
        // its value is the error, and the bounds its type arguments would have met are not asked.
        let said = said.or_else(|| self.unmet_within(span));
        if let Some(said) = refused.clone().or(said) {
            let at = self.b.item.at(span);
            self.b.obligations.retain(|o| o.2 != at);
            // A result the call's place refuses is that same failure, not a second one.
            let kept = (refused.is_none().then_some(&fd.ret))
                .filter(|r| want.is_none_or(|w| self.fits(r, w)));
            return Self::failed_call(kept, span, said);
        }
        self.solve();
        if fd.same_keys {
            self.same_keys(&args, span);
        }
        let recv = match recv {
            Some(TArg::Value(r)) if !pre.is_empty() && !pure(&r) => {
                let tmp = self.temp("$recv", r.ty.clone());
                let read = TExpr {
                    kind: TK::Var(tmp),
                    ty: r.ty.clone(),
                    span: r.span,
                };
                pre.insert(0, TStmt::Let(tmp, r));
                Some(TArg::Value(read))
            }
            r => r,
        };
        pre.splice(0..0, doms);
        let call = TExpr {
            kind: TK::Call {
                f,
                recv: recv.map(Box::new),
                args,
            },
            ty,
            span,
        };
        let call = self.lend_args(&mut pre, lends, call);
        if held && self.role_structs.role_struct(Role::Recipe).is_some() {
            return self.recipe(pre, call);
        }
        block(pre, call)
    }
    /// `recv.name(args)` of a trait bound on the type parameter `recv` is.
    pub(super) fn bound_call(
        &mut self,
        p: usize,
        recv: TExpr,
        name: &str,
        args: Vec<TArg>,
        span: Span,
    ) -> TExpr {
        for tr in &self.bound_traits(p) {
            let Some(m) = self.method_in(&self.items.t(tr.tr).methods, name) else {
                continue;
            };
            // A lender is called only where its place is used (`for`, an assignment): elsewhere
            // the bound's reading fn of that name is meant (`IndexedMut.at` vs `Indexed.at`).
            if self.items.f(m).region.is_some() && !self.b.mode.allow_region {
                continue;
            }
            self.reach(m);
            let mut tys = vec![recv.ty.clone()];
            tys.extend(tr.args.iter().cloned());
            let ret = self.trait_ret(m, tys);
            return TExpr {
                kind: TK::CallTrait {
                    ctx: self.trait_ctx(tr.tr, name),
                    tr: tr.clone(),
                    method: Sym::of(name),
                    self_ty: Box::new(recv.ty.clone()),
                    targs: Box::default(),
                    sets: Box::default(),
                    recv: Some(Box::new(TArg::Value(recv))),
                    args,
                },
                ty: ret,
                span,
            };
        }
        let shown = self.show(&recv.ty);
        let said = self.fail(
            span,
            Msg::verdict(
                cpl_diag::codes::UNKNOWN_FIELD,
                format!("`{shown}` has no `{name}`"),
            ),
        );
        TExpr {
            kind: TK::Error,
            ty: Ty::Error(said),
            span,
        }
    }
    pub(super) fn call_value(&mut self, callee: TExpr, args: &[CallArg], span: Span) -> TExpr {
        let (ps, r) = match self.shallow(&callee.ty) {
            Ty::Fn(ps, r, _) => (ps, r.result().clone()),
            Ty::Clo(c) => self.clo_sig(&c),
            e @ Ty::Error(_) => {
                self.unresolved_args(callee.span, args);
                return TExpr {
                    kind: TK::Error,
                    ty: e,
                    span,
                };
            }
            t => {
                let said = self.fail(
                    span,
                    Msg::verdict(
                        cpl_diag::codes::NOT_CALLABLE,
                        format!("`{}` cannot be called", self.show(&t)),
                    ),
                );
                return TExpr {
                    kind: TK::Error,
                    ty: Ty::Error(said),
                    span,
                };
            }
        };
        let sig = match self.shallow(&callee.ty) {
            Ty::Clo(c) => match &*c {
                CloRef::Lambda(id, ..) => self.lambdas[id].written.clone(),
                CloRef::Item(_) => Vec::new(),
            },
            _ => Vec::new(),
        };
        // A fn item's value is the item: a call through it binds as a direct call does, its
        // defaults and variadic tail included (R06.1.5).
        let item = match self.shallow(&callee.ty) {
            Ty::Clo(c) => match *c {
                CloRef::Item(f) => Some(f),
                CloRef::Lambda(..) => None,
            },
            _ => None,
        };
        let items = self.items;
        let formals: Vec<Formal> = match &item {
            Some(f)
                if (items.f(f.decl).params.iter()).any(|p| p.variadic || p.default.is_some()) =>
            {
                let sub = Subst {
                    tys: &f.targs,
                    sets: &f.sets,
                };
                self.formals(&sub, f.decl, items.f(f.decl))
            }
            _ => (ps.into_iter().enumerate())
                .map(|(k, ty)| {
                    let at = sig.get(k);
                    Formal::positional(
                        at.map_or("", |s| s.0.as_str()),
                        at.and_then(|s| s.1.clone()),
                        ty,
                    )
                })
                .collect(),
        };
        let (mut pre, args, lends, said) = self.flat_args(args, &formals, span);
        if let Some(said) = said.or_else(|| self.unmet_within(span)) {
            return Self::error_said(span, said);
        }
        let call = TExpr {
            kind: TK::CallValue {
                callee: Box::new(callee),
                args,
            },
            ty: r,
            span,
        };
        let call = self.lend_args(&mut pre, lends, call);
        block(pre, call)
    }
}

/// `all(x > 1 for x in xs)` as the call it means: what is walked, and the test of each `x`.
pub(super) struct TestsForm {
    pub iter: next::Expr,
    /// `x` and `x > 1` of a one-clause generator; `None` when `iter` is the whole generator, of
    /// several clauses or a filter, whose elements are the tests themselves.
    pub each: Option<(next::Pattern, next::Expr)>,
}

/// `all(x > 1 for x in xs)` passed to a fn whose next parameter is a test is `all(xs, x => x > 1)`:
/// a generator of tests is the predicate (R01.10.1, decision 53).
pub(super) fn tests_form(fd: &decls::FnDecl, args: &[CallArg]) -> Option<TestsForm> {
    let [a] = args else { return None };
    let Some(next::Expr::Generator(g)) = a.written() else {
        return None;
    };
    let test = matches!(fd.params.first().map(|p| &p.ty), Some(Ty::Fn(ps, r, _)) if ps.len() == 1 && **r == Ty::Bool);
    if !(fd.self_mode != SelfMode::None && test) {
        return None;
    }
    let clauses: Vec<next::CompClause> = g.clauses().collect();
    // `all(p[i, j] for i in V, j in V)`, `any(x > 0 for x in xs if odd(x))`: the generator's
    // own elements are the tests, `(..).all(t => t)`.
    let ([c], None) = (
        &clauses[..],
        clauses.iter().find_map(|c| c.filters().next()),
    ) else {
        let iter = next::Expr::Generator(g.clone());
        return Some(TestsForm { iter, each: None });
    };
    Some(TestsForm {
        iter: c.iter()?,
        each: Some((c.pattern()?, g.body()?)),
    })
}

/// An integer literal, maybe negated or in parentheses: `3`, `-1`, `1e9`.
fn int_literal(x: &next::Expr) -> bool {
    match x {
        next::Expr::Literal(l) => l.token().is_some_and(|t| match t.kind() {
            TokenKind::Int => true,
            TokenKind::Float => (t.text().split_once(['e', 'E']))
                .is_some_and(|(m, e)| m.parse::<i64>().is_ok() && e.parse::<u32>().is_ok()),
            _ => false,
        }),
        next::Expr::Paren(p) => p.inner().is_some_and(|x| int_literal(&x)),
        next::Expr::Prefix(p) => {
            matches!(p.op_kind(), Some(cpl_syntax::ops::UnOp::Neg))
                && p.operand().is_some_and(|x| int_literal(&x))
        }
        _ => false,
    }
}

/// A lambda with a parameter whose type is not written.
fn open_lambda(x: &next::Expr) -> bool {
    let next::Expr::Lambda(l) = x else {
        return false;
    };
    (l.params()).is_some_and(|ps| ps.lambda_params().iter().any(|p| p.ty.is_none()))
}

impl Infer<'_> {
    /// `n(x, ..)` where `n` names a `@free_form` trait method here: `x.n(..)` (R01.10.1).
    pub(super) fn free_form_call(&self, n: &str, args: &[CallArg]) -> bool {
        args.first()
            .is_some_and(|a| a.label.is_none() && a.written().is_some())
            && (self.syms.get(n)).is_some_and(|s| self.names.free_form(self.b.module, s).is_some())
    }
    /// `count(c == x for c in cs)` where `count` is a `@free_form` member whose next parameter is
    /// a test: `cs.count(c => c == x)`, the member `cs`'s type has, as the plain fn's call reads
    /// it (R01.10.1, decision 323).
    pub(super) fn free_form_tests(
        &mut self,
        n: &str,
        args: &[CallArg],
        (at, id): (Span, NodeId),
        span: Span,
        want: Option<&Ty>,
    ) -> Option<TExpr> {
        let Some(decls::Named::Fn(f)) = self.named(self.b.module, n) else {
            return None;
        };
        let t = tests_form(self.items.f(f), args)?;
        let name = super::member::Called::written(self.syms, n, at, id);
        let seq = self.expr(&t.iter, None);
        self.solve();
        let rt = self.recv_ty(&seq.ty);
        let test_ty = match self.member_named(&rt, name.sym) {
            Some(decls::Member::Method(m, ts, ss)) => {
                let f = self.fnref(m, ts, ss, span);
                let sub = Subst {
                    tys: &f.targs,
                    sets: &f.sets,
                };
                self.items.f(m).params.first().map(|p| sub.ty(&p.ty))
            }
            // A test over an error wants that error: its parameter is the error's.
            _ => self.top_error(&rt).is_some().then(|| rt.clone()),
        };
        let test = self.test_lambda(t.each, test_ty.as_ref(), span);
        let test = [CallArg::held(None, test, span)];
        Some(self.member_on(seq, name, Some(&test), span, want, &[]))
    }
    /// `n(x for x in xs, ..)` where `n` is a free fn with no `self`.
    pub(super) fn fold_form(&self, n: &str, args: &[CallArg]) -> bool {
        args.first().is_some_and(|a| {
            a.label.is_none() && matches!(a.written(), Some(next::Expr::Generator(_)))
        }) && matches!(
            self.named(self.b.module, n),
            Some(decls::Named::Fn(f)) if self.items.f(f).self_ty.is_none()
        )
    }
    /// The parts as one tuple: past the widest tuple, the last part is a tuple of the rest,
    /// nested as far as needed.
    fn nest_parts(&mut self, mut parts: Vec<CallArg>, at: Span) -> TExpr {
        if parts.is_empty() {
            return TExpr {
                kind: TK::Unit,
                ty: Ty::Unit,
                span: at,
            };
        }
        let widest = || {
            (2..parts.len())
                .rev()
                .find(|&n| self.shapes.tuple(n).is_some())
        };
        if let Some(wide) = self.shapes.tuple(parts.len()).map_or_else(widest, |_| None) {
            let rest = parts.split_off(wide - 1);
            let rest_at = Span::new(rest[0].at.start, rest[rest.len() - 1].at.end);
            let nested = self.nest_parts(rest, rest_at);
            parts.push(CallArg::held(None, nested, rest_at));
        }
        let Some(d) = self.shapes.tuple(parts.len()) else {
            let kind = "Tuple".to_string();
            let said = self.fail(at, Unbuilt::Expression { kind });
            return Self::error_said(at, said);
        };
        let targs = self.new_targs(Generic::Struct(d), 0, parts.len(), at);
        let sets = (0..self.items.s(d).n_sets)
            .map(|_| self.new_set())
            .collect();
        self.construct(d, targs, sets, &parts, at, None)
    }
    /// The arguments past the others gathered into the one `..xs` parameter takes: a
    /// tuple when positional, a record when named, in written order (R06.1.5, decision 324).
    fn pack_variadic(
        &mut self,
        args: &[CallArg],
        formals: &[Formal<'_>],
        span: Span,
    ) -> Option<Vec<CallArg>> {
        let at = formals.iter().position(|f| f.variadic)?;
        let v = &formals[at];
        let fixed: Vec<&Formal> = formals.iter().filter(|f| !f.variadic).collect();
        let mut positional = formals[..at].iter().filter(|f| !f.named_only).count();
        let (mut out, mut tuple, mut record) = (Vec::new(), Vec::new(), Vec::new());
        for a in args {
            match &a.label {
                None if positional > 0 => {
                    positional -= 1;
                    out.push(a.clone());
                }
                None => tuple.push(a.clone()),
                Some(n) if fixed.iter().any(|f| f.label == n) => out.push(a.clone()),
                Some(_) => record.push(a.clone()),
            }
        }
        let at = (tuple.iter().chain(&record))
            .map(CallArg::value_at)
            .reduce(|a, b| Span::new(a.start, b.end))
            .unwrap_or(span);
        let one = tuple.len() + record.len() == 1;
        let mut packed = match (tuple.is_empty(), record.is_empty()) {
            (_, true) => self.nest_parts(tuple, at),
            (true, false) => {
                let names: Vec<&str> = record.iter().filter_map(|a| a.label.as_deref()).collect();
                let callee = crate::records::name(&names);
                self.call_named(CalleeName::unwritten(&callee), &[], &record, at, None)
            }
            (false, false) => {
                self.err(
                    at,
                    Msg::verdict(
                        cpl_diag::codes::WRONG_ARG_COUNT,
                        format!(
                            "`..{}` takes positional or named arguments, not both",
                            v.label
                        ),
                    ),
                );
                self.nest_parts(tuple, at)
            }
        };
        // The pack is unwritten: around one argument it spans the call, so the argument's own
        // node stays the one its text names.
        if one {
            packed.span = span;
        }
        out.push(CallArg::held(Some(v.label.to_string()), packed, at));
        Some(out)
    }
    /// The arguments of a call bound to its parameters: positional ones in order, named ones by
    /// label, the rest from their defaults (R06.1.5). In parameter order, after the declarations
    /// of the domains its list literals settled and what must run first to keep the written
    /// left-to-right order (R05.11).
    pub(super) fn args(
        &mut self,
        args: &[CallArg],
        formals: &[Formal<'_>],
        span: Span,
    ) -> super::counted::BoundArgs {
        self.resolve_labels(args, formals);
        let packed;
        let args = match self.pack_variadic(args, formals, span) {
            Some(p) => {
                packed = p;
                &packed[..]
            }
            None => args,
        };
        let doms = self.call_list_mark();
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
            misbound.get_or_insert(self.fail(
                span,
                Msg::verdict(
                    cpl_diag::codes::WRONG_ARG_COUNT,
                    format!("expected {} arguments, found {}", formals.len(), args.len()),
                ),
            ));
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
            self.b.obligations.retain(|o| o.2 != at);
        }
        // A lambda with unwritten parameter types is checked after the other arguments, whose
        // types and bounds may fix the ones it takes (R06.1.2).
        // So is an integer literal for a parameter bound by `Domain`: the domain the others fix
        // makes it a position of that domain (R04.2.18).
        let late: Vec<bool> = (args.iter().enumerate())
            .map(|(k, a)| {
                let Some(x) = a.written() else {
                    return false;
                };
                let position = int_literal(x)
                    && (slot.iter().position(|s| *s == Some(k)))
                        .is_some_and(|i| self.domain_var(&formals[i].ty));
                position || open_lambda(x)
            })
            .collect();
        let mut typed: Vec<Option<TArg>> = (0..args.len()).map(|_| None).collect();
        let mut lent: Vec<Option<(Vec<TStmt>, Lend)>> = (0..args.len()).map(|_| None).collect();
        for pass in [false, true] {
            if pass {
                self.solve();
            }
            for (k, a) in args.iter().enumerate() {
                if late[k] != pass {
                    continue;
                }
                typed[k] = match self.slot_of(a, k, &slot, formals) {
                    Some(i) => match (formals[i].mutable, lent_index(a)) {
                        (true, Some((ix, marked, unwraps))) if !self.cuts_view(&ix) => {
                            let at = self.at(&ix);
                            let mut hoisted = Vec::new();
                            match self.hoist_place(&ix, &mut hoisted) {
                                Ok((root, keys)) => {
                                    // The cell's type is met with the parameter's where it is lent.
                                    let ty = root.ty.clone();
                                    let place = self.mut_arg(a, marked, root.clone(), at, &ty);
                                    let ty = formals[i].ty.clone();
                                    let lend = Lend {
                                        slot: i,
                                        read: false,
                                        unwraps,
                                        root,
                                        keys,
                                        at,
                                        ty,
                                    };
                                    lent[k] = Some((hoisted, lend));
                                    Some(place)
                                }
                                Err(said) => Some(TArg::Value(Self::error_said(at, said))),
                            }
                        }
                        _ => {
                            self.b.mode.no_view = formals[i].grows;
                            let arg = self.formal_arg(a, &formals[i]);
                            self.b.mode.no_view = false;
                            Some(arg)
                        }
                    },
                    None => {
                        self.arg_expr(a, None);
                        None
                    }
                };
            }
        }
        let mut lent_roots = BTreeSet::new();
        for (_, l) in lent.iter().flatten() {
            super::free::free_vars(&l.root, false, &mut lent_roots, &mut BTreeSet::new());
        }
        // R05.8.2: a read of a cell of what the call lends a cell of reaches its cell the same
        // way, so ownership sees which element each one is.
        for (k, a) in args.iter().enumerate() {
            let (Some(TArg::Value(v)), None, Some((next::Expr::Index(ix), false, 0))) =
                (&typed[k], &lent[k], lent_index(a))
            else {
                continue;
            };
            let mut used = BTreeSet::new();
            super::free::free_vars(v, false, &mut used, &mut BTreeSet::new());
            let slot = slot.iter().position(|s| *s == Some(k));
            let (Some(slot), false) = (slot, used.is_disjoint(&lent_roots) || self.is_error(&v.ty))
            else {
                continue;
            };
            let (at, ty, mut hoisted) = (self.at(&ix), v.ty.clone(), Vec::new());
            if let Ok((root, keys)) = self.unrecorded(|cx| cx.hoist_indices(&ix, &mut hoisted)) {
                lent[k] = Some((
                    hoisted,
                    Lend {
                        slot,
                        root,
                        keys,
                        at,
                        ty,
                        read: true,
                        unwraps: 0,
                    },
                ));
            }
        }
        // Bound in another order than written, or with a default before a written argument: the
        // written ones that compute something run first, in order.
        let written: Vec<usize> = slot.iter().flatten().copied().collect();
        let last = slot.iter().rposition(Option::is_some);
        // A lent index's keys are read where it is written, so the others are kept in order.
        let reordered = written.windows(2).any(|w| w[0] > w[1])
            || last.is_some_and(|l| slot[..l].iter().any(Option::is_none))
            || lent.iter().any(Option::is_some);
        let mut pre = Vec::new();
        if reordered {
            for (k, t) in typed.iter_mut().enumerate() {
                if let Some((keys, _)) = &mut lent[k] {
                    pre.append(keys);
                    continue;
                }
                // A built struct's parts are read one by one, so a name in it (a variadic
                // pack's) stays the name the struct reads where it is made, not a value moved
                // into a temp.
                let Some(TArg::Value(v)) = t else { continue };
                // A read of what the call lends a cell of is read inside the lend, where
                // ownership sees the two together (R10).
                let mut used = BTreeSet::new();
                super::free::free_vars(v, false, &mut used, &mut BTreeSet::new());
                if !used.is_disjoint(&lent_roots) {
                    continue;
                }
                let mut parts = vec![v];
                while let Some(v) = parts.pop() {
                    if pure(v) {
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
                    let ty = v.ty.clone();
                    let tmp = self.temp("$arg", ty.clone());
                    let read = TExpr {
                        kind: TK::Var(tmp),
                        ty,
                        span: v.span,
                    };
                    pre.push(TStmt::Let(tmp, std::mem::replace(v, read)));
                }
            }
        }
        let mut out = Vec::with_capacity(formals.len());
        for (i, f) in formals.iter().enumerate() {
            out.push(match slot[i].and_then(|k| typed[k].take()) {
                Some(TArg::Value(v)) if f.variadic => TArg::Value(TExpr {
                    ty: v.ty.clone(),
                    span: v.span,
                    kind: TK::Pack(Box::new(v)),
                }),
                Some(a) => a,
                None => {
                    if let Some(r) = &f.reject {
                        let at = self.b.item.at(span);
                        let r = Rejected {
                            when: r.when.clone(),
                            code: r.code,
                            text: r.text.clone(),
                        };
                        self.b.rejects.push((at, r));
                    }
                    TArg::Value(match f.default {
                        Some((e, m, ref item, ref named, owner)) => {
                            if let Some(s) = owner {
                                let targs: Vec<Ty> = named.iter().map(|n| n.1.clone()).collect();
                                self.settle_defaults(s, &targs);
                            }
                            self.b.default_int.push(f.ty.clone());
                            self.default_arg((e, m, item.clone()), named, &f.ty, span)
                        }
                        None => self.unsaid_node(span),
                    })
                }
            });
        }
        if formals.iter().any(|f| f.written.is_some()) {
            self.check_jagged(formals, &mut out, &mut pre);
        }
        let lends = lent.into_iter().flatten().map(|(_, l)| l).collect();
        let fault = misbound.or_else(|| self.arg_fault(&out));
        (self.settle_list_doms(doms), pre, out, lends, fault)
    }
    /// `f(mut a[i])`: the call runs in the region that lends `a[i]`'s cell through its
    /// `IndexGet` role (R05.3.3), each lent index's region holding the next, so ownership
    /// sees every cell the call holds at once (R05.3.4).
    pub(super) fn lend_args(
        &mut self,
        out: &mut Vec<TStmt>,
        mut lends: Vec<Lend>,
        call: TExpr,
    ) -> TExpr {
        if lends.is_empty() {
            return call;
        }
        let l = lends.remove(0);
        let (ty, span) = (call.ty.clone(), call.span);
        let unit = matches!(self.shallow(&ty), Ty::Unit);
        let tmp = (!unit).then(|| self.temp("$lent", ty.clone()));
        if let Some(tmp) = tmp {
            let unset = TExpr {
                kind: TK::Unset,
                ty: ty.clone(),
                span,
            };
            out.push(TStmt::Let(tmp, unset));
        }
        let inner: super::cell::InCell<'_, Self> = Box::new(move |this, cell, body| {
            let mut call = call;
            let cell = this.payloads(cell, l.unwraps);
            this.unify_said(l.at, &cell.ty, &l.ty);
            match call_args(&mut call).and_then(|a| a.get_mut(l.slot)) {
                Some(a) => {
                    *a = if l.read {
                        TArg::Value(cell)
                    } else {
                        TArg::Mut(cell)
                    }
                }
                None => this.err(l.at, Msg::internal("a lent index outside a call")),
            }
            let v = this.lend_args(body, lends, call);
            body.push(match tmp {
                Some(tmp) => {
                    let to = TExpr {
                        kind: TK::Var(tmp),
                        ty: v.ty.clone(),
                        span,
                    };
                    TStmt::Assign(to, v)
                }
                None => TStmt::Expr(v),
            });
        });
        self.through_cell(l.root, l.keys, l.at, out, inner);
        match tmp {
            Some(tmp) => TExpr {
                kind: TK::Var(tmp),
                ty,
                span,
            },
            None => TExpr {
                kind: TK::Unit,
                ty: Ty::Unit,
                span,
            },
        }
    }
    /// `f(a, b)` for `fn f(n: 0..=30, k: 0..=n)`: each argument is bound to its parameter's
    /// name, so `k`'s written range reads `n` as `a`, and `b` is checked into it here, at the
    /// call, where an ordinary range parameter's argument is (R06.4.1).
    fn check_jagged(&mut self, formals: &[Formal<'_>], out: &mut [TArg], pre: &mut Vec<TStmt>) {
        self.b.scopes.push(HashMap::new());
        for (f, a) in formals.iter().zip(out.iter_mut()) {
            if let (TArg::Value(v), false) = (a, f.variadic) {
                let ty = v.ty.clone();
                let tmp = self.bind(f.name, ty.clone());
                let read = TExpr {
                    kind: TK::Var(tmp),
                    ty,
                    span: v.span,
                };
                pre.push(TStmt::Let(tmp, std::mem::replace(v, read)));
            }
        }
        for (f, a) in formals.iter().zip(out.iter()) {
            let (Some(w), TArg::Value(v)) = (&f.written, a) else {
                continue;
            };
            if let Some(checks) = self.spelled_arg(w, v) {
                pre.extend(checks);
                continue;
            }
            let ty = self.unrecorded(|cx| cx.body_ty_open(w, &[], pre, false));
            let checked = self.coerce(v.clone(), &ty, Why::Unsaid);
            let tmp = self.temp("$jagged", ty);
            pre.push(TStmt::Let(tmp, checked));
        }
        self.b.scopes.pop();
    }
    pub(super) fn arg(&mut self, a: &CallArg, pty: &Ty, pmut: bool, why: super::why::Why) -> TArg {
        let x = match &a.value {
            ArgValue::Written(x) => x,
            ArgValue::Checked(v) => {
                // A place checked already and lent `mut` (a made fn's `mut out`).
                let place = matches!(v.kind, TK::Var(_) | TK::Field(..));
                if pmut && a.mutable && place && self.unify(&v.ty, pty) {
                    return TArg::Mut((**v).clone());
                }
                if pmut {
                    let text = "an argument checked already is given to a `mut` parameter";
                    self.err(a.at, Msg::internal(text));
                }
                let v = self.lift_item((**v).clone(), pty);
                return TArg::Value(self.coerce(v, pty, why));
            }
            ArgValue::Punned if pmut => {
                let n = a.label.as_deref().unwrap_or_default();
                let p = self.name(n, a.at, a.id);
                return self.mut_arg(a, false, p, a.at, pty);
            }
            ArgValue::Punned => {
                let v = self.punned(a, Some(pty));
                let v = self.lift_item(v, pty);
                return TArg::Value(self.coerce(v, pty, why));
            }
            ArgValue::Missing => return TArg::Value(self.unread(a.at)),
        };
        let at = self.at(x);
        let marked = matches!(x, next::Expr::Mut(_));
        let inner = match x {
            next::Expr::Mut(m) => m.inner(),
            x => Some(x.clone()),
        };
        let Some(inner) = inner else {
            return TArg::Value(self.unread(at));
        };
        if pmut {
            let p = self.place(&inner);
            self.mut_arg(a, marked, p, at, pty)
        } else {
            let v = self.expr_for(&inner, Some(Want::new(pty, why)));
            let v = self.lift_item(v, pty);
            TArg::Value(self.coerce(v, pty, why))
        }
    }
    /// `by:` of `f(by:)`: the variable `by`, read as a name written there would be.
    fn punned(&mut self, a: &CallArg, want: Option<&Ty>) -> TExpr {
        self.name_value(a.label.as_deref().unwrap_or_default(), want, a.at, a.id)
    }
    /// The place `p` lent to a `mut` parameter of type `pty`; `marked` when written `mut x`.
    fn mut_arg(&mut self, a: &CallArg, marked: bool, p: TExpr, at: Span, pty: &Ty) -> TArg {
        if !a.mutable && !marked {
            self.err(
                at,
                Msg::verdict(
                    cpl_diag::codes::MISSING_MUT_AT_CALL,
                    "a `mut` parameter is marked `mut` at the call",
                ),
            );
        }
        if self
            .view_as(&self.shallow(&p.ty), &self.shallow(pty))
            .is_some()
        {
            let said = self.fail(at, Unbuilt::MutView);
            return TArg::Mut(Self::error_said(at, said));
        }
        let cannot = ", so it cannot be lent `mut`";
        if let Some(msg) = self.fixed_root(&p, cpl_diag::codes::MUT_OF_IMMUTABLE, cannot) {
            self.err(at, msg);
        }
        self.unify_said(at, &p.ty, pty);
        TArg::Mut(p)
    }
    /// Each of struct `s`'s type parameters a call of its own fn left open, settled to the
    /// parameter's default, as on a constructor (R08.2.5).
    pub(super) fn settle_defaults(&mut self, s: StructId, targs: &[Ty]) {
        let Some(ds) = self.shapes.struct_defaults(s) else {
            return;
        };
        for (i, d) in ds.iter().enumerate().take(targs.len()) {
            let open = matches!(self.shallow(&targs[i]), Ty::Var(_)) && !self.failed(&targs[i]);
            if let (Some(d), true) = (d, open) {
                let d = Subst {
                    tys: targs,
                    sets: &[],
                }
                .ty(d);
                self.guide(&targs[i], &d);
            }
        }
    }
    /// Whether `n` names the fn filling the `print` or `write` role here (R11.6.1).
    pub(super) fn names_io(&self, n: &str) -> bool {
        let io = [Role::Print, Role::Write].map(|r| self.rows.role_fn(r));
        matches!(self.named(self.b.module, n), Some(Named::Fn(f)) if io.contains(&Some(f)))
    }
    /// `print`'s `sep:` and `precision:` from the innermost `with io` where it is written, unless
    /// the call names them (R09.1.2, R10.3.4).
    pub(super) fn io_args(&self, args: &[CallArg]) -> Vec<CallArg> {
        let mut out = args.to_vec();
        let Some(Named::Context(io)) = self.named(self.b.module, "io") else {
            return out;
        };
        for field in ["sep", "precision"] {
            let named = |a: &CallArg| a.label.as_deref() == Some(field);
            let set = (self.b.frames.iter().rev()).find(|x| x.ctx == io && x.field == field);
            if let (false, Some(x)) = (args.iter().any(named), set) {
                let at = self.at(&x.value);
                out.push(CallArg::labelled(
                    Some(field.into()),
                    Some(x.value.clone()),
                    at,
                ));
            }
        }
        out
    }
    /// `all(x > 1 for x in xs)`'s arguments: `xs`, then `x => x > 1`, checked once `xs` has
    /// fixed the type of `x`.
    fn tests_args(
        &mut self,
        f: &FnRef,
        fd: &decls::FnDecl,
        t: TestsForm,
        span: Span,
    ) -> Vec<CallArg> {
        let sub = Subst {
            tys: &f.targs,
            sets: &f.sets,
        };
        let iter_at = self.at(&t.iter);
        let mut seq = self.expr(&t.iter, None);
        if let Some(st) = &fd.self_ty {
            let st = sub.ty(st);
            let st = self.fresh_sets(&st);
            seq = self.coerce(seq, &st, Why::Unsaid);
        }
        self.solve();
        let want = fd.params.first().map(|p| sub.ty(&p.ty));
        let test = self.test_lambda(t.each, want.as_ref(), span);
        vec![
            CallArg::held(None, seq, iter_at),
            CallArg::held(None, test, span),
        ]
    }
    /// The domains a type this body writes may name: its own, over the top level's.
    pub(super) fn b_doms(&self) -> decls::Doms<'_> {
        decls::Doms {
            own: &self.b.doms,
            // Only the program's top level declares domains; a std body never sees them.
            top: (self.b.module == self.program).then_some(self.doms),
        }
    }
    /// The declarations' view of this body's names, for a type a body writes.
    pub(super) fn with_body_scope<R>(&self, f: impl FnOnce(&decls::BodyScope) -> R) -> R {
        let scoped = |n: &str| self.owned_named(n);
        f(&decls::BodyScope {
            tables: self.tables,
            names: self.names,
            syms: &self.b.syms.over(self.syms),
            m: self.b.module,
            generics: &self.b.generics,
            doms: self.b_doms(),
            scoped: &scoped,
            item: self.b.item.clone(),
            seen: false,
        })
    }
}

/// Whether a rejection holds: each `when` type is the one named; it cannot, one is not and no
/// type parameter of the fn it sits in could make it so; `None` when those leave it open.
pub(super) fn rejects(when: &[(Ty, Ty)]) -> Option<bool> {
    fn could_be(t: &Ty, is: &Ty) -> bool {
        match (t, is) {
            (Ty::Param(_), _) => true,
            (Ty::Struct(a, ts, _), Ty::Struct(b, us, _)) => {
                a == b && ts.len() == us.len() && ts.iter().zip(us).all(|(t, u)| could_be(t, u))
            }
            _ => t == is,
        }
    }
    if when.iter().all(|(t, is)| t == is) {
        Some(true)
    } else if when.iter().all(|(t, is)| could_be(t, is)) {
        None
    } else {
        Some(false)
    }
}

/// The arguments of a built call, where a lent index's cell is given.
fn call_args(call: &mut TExpr) -> Option<&mut Vec<TArg>> {
    match &mut call.kind {
        TK::Call { args, .. } | TK::CallValue { args, .. } | TK::CallTrait { args, .. } => {
            Some(args)
        }
        _ => None,
    }
}

/// A `mut` parameter's argument written as an index: its cell is lent around the call.
pub(super) struct Lend {
    slot: usize,
    root: TExpr,
    keys: Vec<super::cell::Level>,
    at: Span,
    ty: Ty,
    /// A cell read by value, not lent to the parameter.
    read: bool,
    /// How many `!`s take the payload of the cell: `mut m[i]!` (decision 776).
    unwraps: usize,
}

/// Whether `f`'s type parameter `i` is in its result and in no parameter or `self`, nor in
/// a bound of one that is: only the place its value goes can fix it, as `read`'s `T`
/// (R01.3.4), where `collect`'s `T` is its `S: Seq<T>`'s. A `@coerce` fn is no written
/// call: the list a `[D]T` is wanted for keys a domain of its own (R04.8.10).
pub(super) fn only_in_result(
    items: &dyn super::Items,
    rows: &dyn super::views::RoleRows,
    f: FnId,
    i: usize,
) -> bool {
    if rows.marked(f, Decorator::Coerce) {
        return false;
    }
    let mut ret = BTreeSet::new();
    cpl_ty::ty::params_in(&items.f(f).ret, &mut ret);
    ret.contains(&i) && !given(items, f).contains(&i)
}

/// The type parameters of `f` its parameters and `self` fix, with those their bounds then fix.
pub(super) fn given(items: &dyn super::Items, f: FnId) -> BTreeSet<usize> {
    let fd = items.f(f);
    let mut given = BTreeSet::new();
    for t in (fd.params.iter().map(|p| &p.ty)).chain(fd.self_ty.as_ref()) {
        cpl_ty::ty::params_in(t, &mut given);
    }
    let mut grew = true;
    while grew {
        grew = false;
        for (j, b) in fd.bounds.iter().chain(&fd.implied) {
            if given.contains(j) {
                let n = given.len();
                (b.args.iter()).for_each(|t| cpl_ty::ty::params_in(t, &mut given));
                grew |= given.len() > n;
            }
        }
    }
    given
}
