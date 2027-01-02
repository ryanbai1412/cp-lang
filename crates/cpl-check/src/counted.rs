//! A domain's positions and a sequence's count read as `Int`s, the domain a list's count
//! makes, and the `@coerce` fn that reads a list as `[D]T` (R04.3.4, R04.4.30, R04.8.10).
use super::call::{CallArg, Lend};
use super::formal::Formal;
use super::*;
use cpl_items::decls::Role;
use cpl_ops::intrinsic::{DomainOp, Intrinsic};

/// A call's arguments bound to its parameters: the list literals they settle, what runs
/// before the call, the arguments, what they lend, and the cause of the call's error when one
/// does not bind or is in error.
pub(super) type BoundArgs = (Vec<TStmt>, Vec<TStmt>, Vec<TArg>, Vec<Lend>, Option<Cause>);

impl Infer<'_> {
    pub(super) fn static_axis(&self, re: &next::RangeExpr) -> bool {
        let at = decls::BodyScope {
            tables: self.tables,
            names: self.names,
            syms: &self.b.env.syms.over(self.syms),
            m: self.b.module,
            generics: &self.b.generics,
            doms: self.b_doms(),
            scoped: &|_| None,
            item: self.b.item.clone(),
            seen: false,
            drawn: false,
        };
        decls::static_axis(&at, re)
    }

    /// The axis `[e]` keys an array by: a domain, a constant range, or a domain of its own.
    pub(super) fn axis_of(
        &mut self,
        e: &next::Expr,
        span: Span,
        pre: &mut Vec<TStmt>,
    ) -> Option<Ty> {
        if let Some(t) = self.type_path(e) {
            self.resolve_domain_path(e, &t);
            return Some(t);
        }
        // A counted axis `[3]` is the range `0..3`, as the written type `[3]T` is (R02.8.1).
        if let Some(n) = decls::literal_int(e).filter(|&n| n >= 0) {
            return Some(Ty::Range(0, n - 1));
        }
        if let next::Expr::Range(re) = e {
            if self.static_axis(re) {
                let scoped = |n: &str| self.owned_named(n);
                let at = decls::BodyScope {
                    tables: self.tables,
                    names: self.names,
                    syms: &self.b.env.syms.over(self.syms),
                    m: self.b.module,
                    generics: &self.b.generics,
                    doms: self.b_doms(),
                    scoped: &scoped,
                    item: self.b.item.clone(),
                    seen: false,
                    drawn: false,
                };
                let (t, errs) = decls::range_type(&at, re);
                for e in errs {
                    self.err(span, e);
                }
                return Some(t);
            }
        }
        self.value_axis(e, span, pre)
    }
    /// A filled table evaluates its axis, then its cell value, each exactly once.
    pub(super) fn table_fill(
        &mut self,
        t: &next::TableFill,
        span: Span,
        want: Option<&Ty>,
    ) -> Option<TExpr> {
        let mut pre = Vec::new();
        let index = t.list()?.elems().next()?;
        let value = t.fill()?;
        let array = self.array_id()?;
        let axis = self.axis_of(&index, span, &mut pre)?;
        let cell = want.and_then(|w| {
            let Ty::Struct(a, ts, _) = self.shallow_ref(w) else {
                return None;
            };
            ts.get(1).filter(|_| *a == array).cloned()
        });
        let v = self.expr_as_typed(&value, cell.as_ref());
        let ty = Ty::Struct(
            array,
            vec![axis, cell.unwrap_or_else(|| v.ty.clone())],
            Vec::new(),
        );
        Some(super::expr::block(
            pre,
            self.fill(v, ty, span, Why::Checked),
        ))
    }

    /// The cause of the first argument in error: the call it is given to is the error too.
    pub(super) fn arg_fault(&self, args: &[TArg]) -> Option<Cause> {
        self.error_in(args.iter().map(|(TArg::Value(v) | TArg::Mut(v))| v))
    }
    /// A call whose arguments failed: it keeps a `declared` result no argument decides
    /// (`add(total,` is an `Int`, check.md 4.3), else it is the error.
    pub(super) fn failed_call(declared: Option<&Ty>, span: Span, said: Cause) -> TExpr {
        let kept = declared.filter(|t| {
            let mut params = std::collections::BTreeSet::new();
            cpl_ty::ty::params_in(t, &mut params);
            params.is_empty() && super::unify::ground(t)
        });
        match kept {
            Some(ty) => TExpr {
                kind: TK::Error,
                ty: ty.clone(),
                span,
            },
            None => Self::error_said(span, said),
        }
    }
    /// The cause of the first of `es` that is an error node.
    pub(super) fn error_in<'e>(&self, es: impl IntoIterator<Item = &'e TExpr>) -> Option<Cause> {
        es.into_iter().find_map(|e| {
            let Ty::Error(c) = self.shallow(&e.ty) else {
                return None;
            };
            Some(c)
        })
    }
    /// Two compared operands, an anonymous range's position (or `?` one) beside an `Int` (or
    /// `?Int`), both read as `Int`s: its positions are the `Int`s in it (R04.4.30).
    pub(super) fn compared_ints(&mut self, l: TExpr, r: TExpr) -> (TExpr, TExpr) {
        if self.anonymous_position(&l.ty) && self.int_or_optional(&r.ty) {
            return (self.int_read(l), r);
        }
        if self.anonymous_position(&r.ty) && self.int_or_optional(&l.ty) {
            return (l, self.int_read(r));
        }
        (l, r)
    }
    /// Whether `t` is an anonymous range's position, or `?` one.
    fn anonymous_position(&self, t: &Ty) -> bool {
        let inner = self.optional_of(t).unwrap_or_else(|| self.shallow(t));
        matches!(self.shallow_ref(&inner), Ty::Dom(d) if self.sticky.domains[&d].anonymous())
    }
    fn int_or_optional(&self, t: &Ty) -> bool {
        let inner = self.optional_of(t).unwrap_or_else(|| self.shallow(t));
        self.shallow(&inner) == Ty::Int
    }
    /// An anonymous range's position as its `Int`; a `?` one as a `?Int`, mapped where present.
    fn int_read(&mut self, e: TExpr) -> TExpr {
        let Some(inner) = self.optional_of(&e.ty) else {
            return self.coerce(e, &Ty::Int, Why::Checked);
        };
        let span = e.span;
        let int = self.optional_ty(Ty::Int, span);
        let (hold, flag, val) = self.opened(e, inner);
        let present = self.coerce(val, &Ty::Int, Why::Checked);
        let present = self.some(present, int.clone());
        let absent = self.none_value(Some(&int), span);
        let kind = TK::If(Box::new(flag), Box::new(present), Box::new(absent));
        super::expr::block(
            hold,
            TExpr {
                kind,
                ty: int,
                span,
            },
        )
    }
    /// A position of a domain: of a declared one, or of a type parameter used as one.
    pub(super) fn is_position(&self, t: &Ty) -> bool {
        let (t, positions) = (self.shallow(t), self.rows.role_trait(Role::Positions));
        if let Ty::Param(i) = t {
            return (self.bound_traits(i).iter()).any(|b| Some(b.tr) == positions);
        }
        matches!(t, Ty::Dom(_))
    }
    /// A position's integer. On a type parameter that is its `Domain` impl's `dom_ord` member,
    /// reached here so the impl an instance runs is checked (R04.2.15).
    pub(super) fn position_int(&mut self, e: TExpr) -> TExpr {
        if matches!(self.shallow_ref(&e.ty), Ty::Param(_)) {
            let items = self.items;
            // In declaration order, so the fns it reads are the same each run.
            let ord = (self.rows.role_trait(Role::Positions).iter())
                .flat_map(|tr| self.methods.trait_fns(*tr))
                .map(|(_, m)| m)
                .find(|&m| items.f(m).intrinsic == Some(Intrinsic::Domain(DomainOp::Ord)));
            if let Some(m) = ord {
                self.reach(m);
            }
        }
        TExpr {
            span: e.span,
            kind: TK::DomOrd(Box::new(e)),
            ty: Ty::Int,
        }
    }
    /// The domain of its own a list keys where `[D]T` is wanted and nothing fixed `D`: `0..` the
    /// key past its last, its `@role(views)` getter, so a view keeps its keys (R04.8.10,
    /// R07.4.17); `0..` its length where it has none. The list is held once in `out` and read
    /// as that hold.
    pub(super) fn own_domain(&mut self, d: &Ty, list: TExpr, out: &mut Vec<TStmt>) -> TExpr {
        let span = list.span;
        let list = if matches!(list.kind, TK::Var(_)) {
            list
        } else {
            self.hold(list, "$listed", out)
        };
        let window = (self.rows.role_trait(Role::Views)).filter(|tr| self.has_impl(&list.ty, *tr));
        let ends = window.or_else(|| self.rows.role_trait(Role::Counted));
        let Some(count) = ends.and_then(|tr| self.count_of(tr, list.clone(), out)) else {
            return list;
        };
        let zero = TExpr {
            kind: TK::Int(0),
            ty: Ty::Int,
            span,
        };
        let (lo, end, within) = self.typed_ends(zero, count, false);
        let i = self.declare_anonymous(lo, end, within, Shown::RunTimeEnds, span, out);
        self.guide(d, &Ty::Dom(i));
        list
    }
    /// The positions `0..n` of a list literal of `n` elements where `[D]T` is wanted and nothing
    /// fixed `D` (R04.4.30).
    pub(super) fn literal_domain(&mut self, d: &Ty, n: usize, span: Span, out: &mut Vec<TStmt>) {
        let int = |k: usize| TExpr {
            kind: TK::Int(k as _),
            ty: Ty::Int,
            span,
        };
        let (lo, end, within) = self.typed_ends(int(0), int(n), false);
        let shown = Shown::Ends(format!("0..{n}"));
        let i = self.declare_anonymous(lo, end, within, shown, span, out);
        self.guide(d, &Ty::Dom(i));
    }
    /// The declarations of the list literals since `mark` whose `D` nothing fixed, each set to
    /// its positions `0..n` before its result meets anything (R04.8.10).
    pub(super) fn settle_list_doms(&mut self, mark: usize) -> Vec<TStmt> {
        let mut out = Vec::new();
        for (d, n, span) in self.b.close.list_doms.split_off(mark) {
            if matches!(self.shallow_ref(&d), Ty::Var(_)) {
                self.literal_domain(&d, n, span, &mut out);
            }
        }
        out
    }
    /// The call's arguments as `args` binds them, after the declarations of the domains its
    /// list literals settled.
    pub(super) fn flat_args(
        &mut self,
        recv: Option<&TArg>,
        args: &[CallArg],
        formals: &[Formal<'_>],
        span: Span,
    ) -> (Vec<TStmt>, Vec<TArg>, Vec<Lend>, Option<Cause>) {
        let (mut doms, pre, args, lends, fault) = self.args(recv, args, formals, span);
        doms.extend(pre);
        (doms, args, lends, fault)
    }
    /// Where the list literals the call being checked settles start: at its receiver's, when
    /// one was checked before its arguments, else at its arguments'.
    pub(super) fn call_list_mark(&mut self) -> usize {
        let n = self.b.close.list_doms.len();
        self.b.close.recv_doms.take().map_or(n, |m| m.min(n))
    }
    /// `xs`'s count through its impl of the role trait `tr`'s first getter (`@role(counted)`'s
    /// `len`, `@role(views)`'s end), `xs` read once in `out`.
    pub(super) fn count_of(
        &mut self,
        tr: TraitId,
        xs: TExpr,
        out: &mut Vec<TStmt>,
    ) -> Option<TExpr> {
        let (span, ty) = (xs.span, xs.ty.clone());
        let fns = self.methods.trait_fns(tr);
        let &(n, m) = fns.iter().find(|(_, m)| self.items.f(*m).getter)?;
        let method = self.items.text(n);
        // A variable is read where it is; any other value is held first, so it runs once.
        let recv = if matches!(xs.kind, TK::Var(_)) {
            xs
        } else {
            let v = self.temp(&format!("$counted{}", self.dom_nth()), ty.clone());
            out.push(TStmt::Let(v, xs));
            TExpr {
                kind: TK::Var(v),
                ty: ty.clone(),
                span,
            }
        };
        self.reach(m);
        let r = decls::TraitRef { tr, args: vec![] };
        self.owe(ty.clone(), r.clone(), span, Origin::Bound);
        let (result, ctx) = self.trait_ret(m, vec![ty.clone()]);
        let kind = TK::CallTrait {
            ctx,
            tr: r,
            method: Sym::of(method),
            recv: Some(Box::new(TArg::Value(recv))),
            self_ty: Box::new(ty),
            targs: Box::new([]),
            sets: Box::default(),
            args: vec![],
        };
        Some(TExpr {
            kind,
            ty: result,
            span,
        })
    }
    /// Where `t`'s `Domain` impl is a blanket one over a trait, `impl<T: Index> Domain for T`,
    /// a static member both give is the walk's, which checks a position before the impl's code
    /// sees it, so `Two.nth(k)` traps outside `0..Two.count` (R04.2.27): drops that trait's
    /// candidates from `found` and gives the walk trait with the rank of their impl.
    pub(super) fn walk_answers(
        &self,
        t: &Ty,
        found: &mut Vec<(decls::TraitRef, FnId)>,
    ) -> Option<(TraitId, u8)> {
        let walk = self.rows.role_trait(Role::Positions)?;
        found.iter().any(|(r, _)| r.tr == walk).then_some(())?;
        let impls = self.impls();
        let best = |tr: TraitId| {
            let any = decls::TraitRef {
                tr,
                args: Vec::new(),
            };
            (impls.best(t, &any).first()).map(|(k, _)| impls.imp(*k))
        };
        let im = best(walk)?;
        let Ty::Param(i) = im.for_ else {
            return None;
        };
        let made_of: Vec<TraitId> = (im.bounds.iter().filter(|(j, _)| *j == i))
            .map(|(_, b)| b.tr)
            .filter(|tr| found.iter().any(|(r, _)| r.tr == *tr))
            .collect();
        let rank = (made_of.iter().filter_map(|&tr| best(tr)))
            .map(|im| decls::impl_rank(self.items, im))
            .min()?;
        found.retain(|(r, _)| !made_of.contains(&r.tr));
        Some((walk, rank))
    }
    /// Core's `@coerce` fn from a struct of `have`'s kind to one of `want`'s. An array reads as
    /// a list only when counted, its keys a list's `0..n` (R02.8.2).
    pub(super) fn coercion(&self, have: &Ty, want: &Ty) -> Option<FnId> {
        let (Ty::Struct(h, args, _), Ty::Struct(w, ..)) = (have, want) else {
            return None;
        };
        let role = |r| self.role_structs.role_struct(r);
        let as_list = role(Role::Array) == Some(*h) && role(Role::List) == Some(*w);
        if as_list && !args.first().is_some_and(|d| self.counts_from_zero(d)) {
            return None;
        }
        self.marks.coercion(*h, Some(*w), false)
    }
    /// The lending `@coerce` fn a read-only slot converts `have` by: a list read as `[D]T`
    /// lends its buffer rather than moving into it (R05.3.1).
    pub(super) fn lent_coercion(&self, have: &Ty, want: &Ty) -> Option<FnId> {
        let (Ty::Struct(h, ..), Ty::Struct(w, ..)) = (have, want) else {
            return None;
        };
        self.coercion(have, want)?;
        self.marks.coercion(*h, Some(*w), true)
    }
    /// A receiver converted to `m`'s `self` type `st` unless it is one (`direct`): a read-only
    /// `self` lends it (R05.3.1). A list literal's `D` there settles with the call's arguments.
    pub(super) fn coerce_recv(&mut self, m: FnId, recv: TExpr, st: &Ty, direct: bool) -> TExpr {
        let mark = self.b.close.list_doms.len();
        let e = self.coerce_self(m, recv, st, direct);
        self.b.close.recv_doms = Some(mark);
        e
    }
    fn coerce_self(&mut self, m: FnId, recv: TExpr, st: &Ty, direct: bool) -> TExpr {
        let fd = self.items.f(m);
        if direct {
            recv
        } else if fd.self_mode == cpl_items::decls::SelfMode::Value && !fd.self_owned {
            self.coerce_read_why(recv, st, Why::Recv(m))
        } else {
            self.coerce(recv, st, Why::Recv(m))
        }
    }
    /// `v` converted to `want` for a slot that only reads it: by the lending `@coerce` fn when
    /// there is one (R05.3.1), said with what wants `want` when it does not fit.
    pub(super) fn coerce_read_why(&mut self, v: TExpr, want: &Ty, why: super::why::Why) -> TExpr {
        let (have, w) = (self.shallow(&v.ty), self.shallow(want));
        match self.lent_coercion(&have, &w) {
            Some(f) => self.coerce_by(f, v, &w),
            None => self.coerce(v, want, why),
        }
    }
    /// Whether `d` is a counted axis, `0..n`: an anonymous range from 0 (R02.8.2).
    fn counts_from_zero(&self, d: &Ty) -> bool {
        let d = self.shallow_ref(d);
        if let Ty::Dom(i) = &d {
            return self.sticky.domains[i].anonymous()
                && self.sticky.domains[i].within.0 == Some(0);
        }
        matches!(d, Ty::Range(0, _))
    }
}
