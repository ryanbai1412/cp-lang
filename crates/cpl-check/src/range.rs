//! Ranges and domains as values (R01.8.4, R04.2).
mod table;

use super::call::{ArgValue, CallArg};
use super::expr::block;
use super::member::Called;
use super::*;
use cpl_base::unbuilt::Unbuilt;
use cpl_items::decls::Role;
use cpl_ops::intrinsic::{DomainOp, Intrinsic};

impl Infer<'_> {
    /// A fn of a domain named as a type (`D.nth(k)`), or of an array type written `[e]`, as
    /// in `[V].filled(0)`.
    pub(super) fn domain_member(
        &mut self,
        base: &next::Expr,
        name: Called,
        call: Option<&[CallArg]>,
        span: Span,
        want: Option<&Ty>,
    ) -> Option<TExpr> {
        // `base` names a type only where a fn of that type answers; otherwise it is read as a
        // value, so what naming it checked and recorded is discarded.
        let mut pre = Vec::new();
        let (dty, named) = self.trial(|cx| {
            if let next::Expr::Generic(g) = base {
                return cx.struct_at(&g.base()?, g.args(), call.map(|_| name), span, &mut pre);
            }
            cx.type_path(base)
                .inspect(|t| cx.resolve_domain_path(base, t))
        });
        let found = dty.and_then(|dty| {
            let found = match &dty {
                Ty::Error(cause) => {
                    self.args_on_error(&dty, call.unwrap_or_default());
                    Some(Self::error_said(span, cause.clone()))
                }
                Ty::Dom(_) => self.domain_fn(dty.clone(), name, call, span),
                // Written generic constructors already have their own inference
                // and expected-result handling in member().
                Ty::Struct(..) if !matches!(base, next::Expr::Generic(_)) => {
                    self.struct_static(dty.clone(), name, call, span)
                }
                Ty::Struct(..) => self.type_static(dty.clone(), name, call, span),
                _ => None,
            };
            found.or_else(|| {
                if name.text == cpl_syntax::grammar::REMOVED_DOMAIN_CUTS
                    && matches!(dty, Ty::Dom(_))
                {
                    let old = cpl_diag::msgs::check::REMOVED_SYNTAX_D_BOUNDS_WAS_RENAMED;
                    let mut msg = Msg::verdict(old.code(), old.say(&[]));
                    let at = self.b.item.at(name.span);
                    msg.fixes
                        .push(cpl_base::msg::Fix::replace(at, Role::Cuts.name()));
                    return Some(Self::error_said(span, self.fail(name.span, msg)));
                }
                let t = self.member_type(&dty, name.text)?;
                Some(self.member_value(t, name, call, span))
            })
        });
        if let Some(e) = found {
            self.commit(named);
            return Some(block(pre, e));
        }
        self.discard(named);
        // `[e].f(args)`: a fn of the array type `[e]_` with no receiver, as in `[V].filled(0)`.
        let (next::Expr::List(l), Some(args)) = (base, call) else {
            return None;
        };
        let [index] = &l.elems().collect::<Vec<_>>()[..] else {
            return None;
        };
        let array = self.role_structs.role_struct(Role::Array)?;
        let m = self.method_in(&self.items.s(array).methods, name.text)?;
        let mut pre = Vec::new();
        let axis = self.axis_of(index, span, &mut pre)?;
        let given = vec![axis, self.new_ty(VarKind::TypeArg(Generic::Fn(m), 1), span)];
        let f = self.fnref(m, given, Vec::new(), span);
        let call = self.call_fn(f, None, args, span, want);
        Some(block(pre, call))
    }
    /// `D.count`, `D.nth(k)`, `D.at(x)` and `D.all`: the core's `Domain` declares them; each
    /// `@intrinsic` one is the domain operation it names (R04.2.8, R04.2.9).
    pub(super) fn domain_fn(
        &mut self,
        dty: Ty,
        name: Called,
        call: Option<&[CallArg]>,
        span: Span,
    ) -> Option<TExpr> {
        let core = [
            self.rows.role_trait(Role::Positions),
            self.rows.role_trait(Role::Order),
        ];
        let m = (core.iter().flatten())
            .find_map(|tr| self.method_in(&self.items.t(*tr).methods, name.text))?;
        self.domain_fn_of(dty, m, name, call, span)
    }
    /// `D.m`, `m` being one of `Domain`'s or `Ordered`'s fns, which the program calls `name`.
    pub(super) fn domain_fn_of(
        &mut self,
        dty: Ty,
        m: FnId,
        name: Called,
        call: Option<&[CallArg]>,
        span: Span,
    ) -> Option<TExpr> {
        let core = [
            self.rows.role_trait(Role::Positions),
            self.rows.role_trait(Role::Order),
        ];
        let tr = (core.into_iter().flatten())
            .find(|tr| self.items.t(*tr).methods.values().any(|&f| f == m))?;
        let fd = self.items.f(m);
        if !super::member::takes(fd, call) {
            return None;
        }
        let Some(op) = fd.intrinsic else {
            let r = decls::TraitRef {
                tr,
                args: Vec::new(),
            };
            return Some(self.static_call(dty, r, m, name, call, span));
        };
        let args = match call {
            None => None,
            Some(
                [CallArg {
                    label: None,
                    value: ArgValue::Written(v),
                    ..
                }],
            ) => Some(self.expr_to(v, &Ty::Int, Why::Param(m, 0))),
            Some(_) => return None,
        };
        let Intrinsic::Domain(op) = op else {
            return None;
        };
        self.resolve_member(
            name,
            Resolution::Method {
                fn_: m,
                targs: vec![dty.clone()],
            },
        );
        self.domain_op(dty, op, args, span)
    }
    /// The domain operation `op` of `D`, with its one `Int` argument if it takes one. The body
    /// of each of `Domain`'s fns that a domain meets without an impl.
    pub(super) fn domain_op(
        &mut self,
        dty: Ty,
        op: DomainOp,
        arg: Option<TExpr>,
        span: Span,
    ) -> Option<TExpr> {
        let mk = |kind, ty| TExpr { kind, ty, span };
        Some(match (op, arg) {
            (DomainOp::Count, None) => mk(TK::DomLen(dty), Ty::Int),
            (DomainOp::Nth, Some(k)) => mk(TK::DomNth(dty.clone(), Box::new(k)), dty),
            (DomainOp::At, Some(x)) => self.domain_at(dty, x, span),
            (DomainOp::Counted, None) => mk(TK::DomCounted(dty), Ty::Bool),
            (DomainOp::Ord, Some(v)) => mk(TK::Ordinal(Box::new(v)), Ty::Int),
            _ => return None,
        })
    }
    /// Whether `t` is a type parameter bound by `Domain`.
    pub(super) fn domain_param(&self, t: &Ty) -> bool {
        let Ty::Param(i) = t else {
            return false;
        };
        (self.bound_traits(*i).iter()).any(|r| Some(r.tr) == self.rows.role_trait(Role::Positions))
    }
    /// A type named in an expression: a domain, a type parameter, or `D.m` for a `@member(m)`
    /// struct, as `V.cuts` is `Cut<V>`.
    pub(super) fn type_path(&mut self, e: &next::Expr) -> Option<Ty> {
        match e {
            next::Expr::Name(n) => {
                let n = n.ident()?;
                match self.lookup(n.text()) {
                    None => self.domain_named(n.text(), n.span()),
                    Some(_) => None,
                }
            }
            next::Expr::Paren(p) => self.type_path(&p.inner()?),
            next::Expr::Field(f) => {
                let b = self.type_path(&f.base()?)?;
                self.member_type(&b, f.name()?.text())
            }
            // An inline tuple of domains is the product domain (R04.2.11).
            next::Expr::Tuple(t) => {
                let xs: Vec<next::Expr> = t.elems().collect();
                if xs.len() < 2 {
                    return None;
                }
                let tuple = self.shapes.tuple(xs.len())?;
                let parts = (xs.iter())
                    .map(|x| self.type_path(x))
                    .collect::<Option<Vec<_>>>()?;
                Some(Ty::Struct(tuple, parts, Vec::new())).filter(|t| self.is_domain(t))
            }
            // So is a record of them, its factors named (R04.2.10).
            next::Expr::Record(r) => {
                let fs: Vec<next::RecordField> = r.fields().collect();
                let names = (fs.iter())
                    .map(|f| f.name().map(|n| n.text().to_string()))
                    .collect::<Option<Vec<String>>>()?;
                let fields = names.iter().map(|n| self.syms.get(n));
                let record = self.shapes.record(&fields.collect::<Option<Vec<_>>>()?)?;
                let parts = (fs.iter().zip(&names))
                    .map(|(f, n)| match f.value() {
                        Some(x) => self.type_path(&x),
                        None => self.domain_named(n, self.at(f)),
                    })
                    .collect::<Option<Vec<_>>>()?;
                Some(Ty::Struct(record, parts, Vec::new())).filter(|t| self.is_domain(t))
            }
            _ => None,
        }
    }
    /// The struct `base` names at the type arguments `args`, as decls gives it when written.
    pub(super) fn struct_at(
        &mut self,
        base: &next::Expr,
        args: Option<next::GenericArgs>,
        called: Option<Called>,
        span: Span,
        pre: &mut Vec<TStmt>,
    ) -> Option<Ty> {
        let next::Expr::Name(n) = base else {
            return None;
        };
        let n = n.ident()?;
        if self.lookup(n.text()).is_some() {
            return None;
        }
        let d = self.struct_named(self.b.module, n.text())?;
        let written: Vec<next::GenericArg> = args.map(|g| g.args().collect()).unwrap_or_default();
        let mut a = Vec::new();
        for t in written {
            let next::GenericArg::Type(t) = t else {
                return None;
            };
            a.push(self.written_argument(Some(d), a.len(), &t, pre));
        }
        let (d, a) = decls::struct_args(self.tables, d, a);
        // Static access and a bare domain check the same parameter kinds as
        // a written type. A getter can otherwise succeed even with a bad key.
        let takes = self.shapes.n_params(d);
        let mut error = a.iter().find_map(|t| self.error_cause(t));
        // A declared static call or variant can infer the trailing parameters
        // from its arguments (R08.2.5). Leave that call to member resolution.
        let infer = a.len() < takes
            && called.is_some_and(|name| {
                super::member::member_of(&self.items.s(d).methods, name).is_some()
                    || self.variant_named(d, name.text).is_some()
            });
        if a.len() != takes && !infer {
            let msg = decls::wrong_type_arg_count(n.text(), takes, a.len());
            error = Some(self.fail(span, msg));
        } else {
            for msg in decls::targ_kinds(n.text(), &self.shapes.value_params(d), &a) {
                error = Some(self.fail(span, msg));
            }
        }
        if let Some(cause) = error {
            return Some(Ty::Error(cause));
        }
        if infer {
            return None;
        }
        let sets = (0..self.shapes.n_sets(d)).map(|_| self.new_set()).collect();
        Some(Ty::Struct(d, a, sets))
    }
    /// A struct type whose constructor takes `n` fields.
    pub(super) fn built_from(&self, t: &Ty, n: usize) -> bool {
        matches!(t, Ty::Struct(s, ..) if self.items.s(*s).fields.len() == n)
    }
    /// `D.m`: the `@member(m)` struct at `D` (R06).
    pub(super) fn member_type(&self, d: &Ty, m: &str) -> Option<Ty> {
        let id = self.shapes.member(self.syms.get(m)?)?;
        (self.items.s(id).n_sets == 0).then(|| Ty::Struct(id, vec![d.clone()], Vec::new()))
    }
    /// `D(x)`: the position of `x`, checked; a library domain (`Cell((0, 2))` of a product)
    /// converts by its `Into` impl.
    pub(super) fn domain_from(&mut self, dty: Ty, x: &next::Expr, span: Span) -> TExpr {
        if let Ty::Struct(..) = dty {
            return self.convert(dty, x, span, Origin::Convert);
        }
        let v = match &dty {
            Ty::Dom(i) if self.sticky.domains[&i].chars => {
                let c = self.expr_to(x, &Ty::Char, Why::Position);
                TExpr {
                    kind: TK::CodeOf(Box::new(c)),
                    ty: Ty::Int,
                    span,
                }
            }
            _ => self.expr_to(x, &Ty::Int, Why::Position),
        };
        TExpr {
            kind: TK::DomFrom(dty.clone(), Box::new(v), CheckKind::Domain),
            ty: dty,
            span,
        }
    }
    /// `lo..hi`, `lo..=hi` and `lo..hi by k` as a value: core's `Range` (R01.8.4).
    pub(super) fn range_value(
        &mut self,
        lo: Option<&next::Expr>,
        hi: Option<&next::Expr>,
        inclusive: bool,
        step: Option<&next::Expr>,
        want: Option<&Ty>,
        span: Span,
    ) -> TExpr {
        let ends = match (lo, hi) {
            (Some(lo), Some(hi)) => self.closed_ends(lo, hi, inclusive, step, want, span),
            _ => self.open_ends(lo, hi, inclusive, step, want, span),
        };
        match ends {
            Ok((args, d)) => self.range_built(args, d, span),
            Err(e) => *e,
        }
    }
    /// The ends of `lo..hi` and the positions they range over, or the range built otherwise.
    fn closed_ends(
        &mut self,
        lo: &next::Expr,
        hi: &next::Expr,
        inclusive: bool,
        step: Option<&next::Expr>,
        want: Option<&Ty>,
        span: Span,
    ) -> Result<(Vec<TExpr>, Ty), Box<TExpr>> {
        // `Int` only by default: an end may be a cut or position whose type the end
        // itself decides, as `(if let l = left[i]: l.r else: D.cuts.nth(0))..r`.
        let first = self.expr(lo, None);
        let first = self.read_end(first, &Why::Checked);
        // An end that is an error node leaves the range one too, not a range of `Int`.
        if self.is_error(&first.ty) {
            self.expr(hi, None);
            return Err(Box::new(Self::error_said(
                span,
                self.error_of(&first.ty, span),
            )));
        }
        let first = match self.unknown(&first.ty) {
            true => self.coerce(first, &Ty::Int, Why::Checked),
            false => first,
        };
        let int_first = step.is_none() && self.shallow(&first.ty) == Ty::Int;
        let first = match self.whole_of(want) {
            // An integer range's cuts are its `Int`s: `u[l..r]` on `[0..4]T` (R04.4.30).
            Some(d) if int_first && self.int_cuts(&d) => {
                let int = |kind| TExpr {
                    kind,
                    ty: Ty::Int,
                    span,
                };
                let lo = self.cut_ordinal(d.clone(), first);
                let hi = self.expr(hi, Some(&Ty::Int));
                let mut hi = match self.shallow(&hi.ty) == Ty::Int {
                    true => self.cut_ordinal(d.clone(), hi),
                    false => self.coerce(hi, &d, Why::Position),
                };
                if inclusive {
                    let one = Box::new(int(TK::Int(1)));
                    hi = int(TK::Bin(BinOp::Add, Box::new(hi), one));
                }
                return Ok((vec![lo, hi, int(TK::Int(1))], d));
            }
            // An `Int` start is a position of the domain, checked when it runs.
            Some(d @ Ty::Dom(_)) if int_first => self.coerce(first, &d, Why::Checked),
            _ => first,
        };
        Err(Box::new(
            self.range_from(first, hi, inclusive, step, want, span),
        ))
    }
    /// `lo..hi` whose `lo` is checked already, as `first`.
    pub(super) fn range_from(
        &mut self,
        first: TExpr,
        hi: &next::Expr,
        inclusive: bool,
        step: Option<&next::Expr>,
        want: Option<&Ty>,
        span: Span,
    ) -> TExpr {
        let ends = match self.ord_ends(&first.ty, step) {
            Some(ord) => Ok(self.domain_range(first, hi, inclusive, want, ord, span)),
            None => match self.endpoint_struct(&first.ty) {
                Some(Ty::Struct(d, targs, sets)) => {
                    let ends = (first, hi);
                    Err(Box::new(self.endpoint_range(
                        ends,
                        inclusive,
                        step,
                        (d, targs, sets),
                        span,
                    )))
                }
                _ => Ok((self.int_ends(first, hi, inclusive, step, span), Ty::Int)),
            },
        };
        match ends {
            Ok((args, d)) => self.range_built(args, d, span),
            Err(e) => *e,
        }
    }
    /// The struct `lo..hi` builds from ends of type `t`: the associated type of `t`'s
    /// `@role(endpoint)` impl (decision 456). `None` for `Int` ends and a domain's positions,
    /// which take `range_literal`.
    pub(super) fn endpoint_struct(&self, t: &Ty) -> Option<Ty> {
        let tr = self.rows.role_trait(Role::Endpoint)?;
        let t = self.shallow_ref(t);
        let int_like = matches!(t, Ty::Int | Ty::Range(..) | Ty::Dom(_));
        if int_like || matches!(t, Ty::Error(_) | Ty::Var(_) | Ty::Param(_)) {
            return None;
        }
        let impls = self.impls();
        let any = decls::TraitRef {
            tr,
            args: Vec::new(),
        };
        let (k, targs) = impls.best(t, &any).into_iter().next()?;
        let sub = Subst {
            tys: &targs,
            sets: &[],
        };
        Some(sub.ty(impls.imp(k).trait_.args.last()?))
    }
    /// `lo..hi` over an endpoint whose range has no positions: its struct from the two ends. Such
    /// a range has no excluded end to include and nothing to step, so `..=` and `by` are E0302.
    fn endpoint_range(
        &mut self,
        (lo, hi): (TExpr, &next::Expr),
        inclusive: bool,
        step: Option<&next::Expr>,
        (d, targs, sets): (StructId, Vec<Ty>, Vec<SetTy>),
        span: Span,
    ) -> TExpr {
        let t = lo.ty.clone();
        let hi = self.expr_to(hi, &t, Why::Start(lo.span));
        // `I128` and `U64` ends have positions: their struct takes the ends as written, whether
        // the end is in, and the step (R01.8.4).
        if matches!(self.shallow_ref(&t), Ty::I128 | Ty::U64) {
            let lit = |kind, ty| TExpr { kind, ty, span };
            let by = match step {
                Some(k) => {
                    let k = self.expr(k, Some(&Ty::Int));
                    self.int_end(k, Why::Step)
                }
                None => lit(TK::Int(1), Ty::Int),
            };
            let through = lit(TK::Bool(inclusive), Ty::Bool);
            let args = [lo, hi, through, by].map(|v| CallArg::held(None, v, span));
            return self.construct(d, targs, sets, &args, span, None);
        }
        if inclusive || step.is_some() {
            let shown = self.show(&t);
            let what = if inclusive { "`..=`" } else { "`by`" };
            let code = cpl_diag::codes::TYPE_MISMATCH;
            let msg =
                format!("a range of `{shown}` ends has no positions, so it cannot take {what}");
            let said = self.fail(span, Msg::verdict(code, msg));
            return Self::error_said(span, said);
        }
        let args = [CallArg::held(None, lo, span), CallArg::held(None, hi, span)];
        self.construct(d, targs, sets, &args, span, None)
    }
    /// The range of positions `args` of `d`, or the error an end is in.
    fn range_built(&mut self, args: Vec<TExpr>, d: Ty, span: Span) -> TExpr {
        if let Some(said) = self.error_in(&args) {
            return Self::error_said(span, said);
        }
        self.range_of(args, d, span)
    }
    /// `lo..` or `..hi`: the open end runs to `Int.MAX` or the end of the given end's domain, or
    /// starts at 0 or the domain's first value (R01.8.4, R04.4.8, R04.4.10).
    fn open_ends(
        &mut self,
        lo: Option<&next::Expr>,
        hi: Option<&next::Expr>,
        inclusive: bool,
        step: Option<&next::Expr>,
        want: Option<&Ty>,
        span: Span,
    ) -> Result<(Vec<TExpr>, Ty), Box<TExpr>> {
        let from = lo.is_some();
        let Some(given) = lo.or(hi) else {
            return Err(Box::new(self.unread(span)));
        };
        let v = self.expr(given, Some(&Ty::Int));
        if let Ty::Error(said) = self.shallow(&v.ty) {
            return Err(Box::new(Self::error_said(span, said)));
        }
        // An `Int` end where positions are wanted is a position, as `lo..hi`'s start is; an
        // exclusive literal end is a cut, so it may be the domain's end (R04.4.25).
        let whole = self.whole_of(want);
        let positions = whole.is_some();
        let int = |kind| TExpr {
            kind,
            ty: Ty::Int,
            span,
        };
        if let Some(d @ Ty::Dom(_)) = &whole {
            if !from && !inclusive && step.is_none() && matches!(v.kind, TK::Int(_)) {
                let hi = self.cut_ordinal(d.clone(), v);
                return Ok((vec![int(TK::Int(0)), hi, int(TK::Int(1))], d.clone()));
            }
        }
        let v = match whole {
            Some(d @ Ty::Dom(_)) if step.is_none() && self.shallow(&v.ty) == Ty::Int => {
                self.coerce(v, &d, Why::Checked)
            }
            _ => self.read_end(v, &Why::Checked),
        };
        let t = self.shallow(&v.ty);
        let past = |e: TExpr| {
            let one = Box::new(int(TK::Int(1)));
            int(TK::Bin(BinOp::Add, Box::new(e), one))
        };
        // `Char` has positions but is no domain: `..'z'` is E0302 (R01.8.4).
        if let Some(ord) = (t != Ty::Char).then(|| self.ord_ends(&t, None)).flatten() {
            if step.is_some() {
                let said = self.fail(span, Unbuilt::ByOnWalk);
                return Err(Box::new(Self::error_said(span, said)));
            }
            let cuts = self.cut_domain(&t);
            let piece = match want.map(|w| self.shallow(w)) {
                Some(Ty::Struct(_, a, _)) if a.len() == 1 => {
                    cuts.clone().filter(|d| self.shallow(&a[0]) == *d)
                }
                _ => None,
            };
            if let Some(d) = piece {
                let (l, h) = if from {
                    (Some(v), None)
                } else {
                    (None, Some(v))
                };
                return Err(Box::new(
                    (self.cut_piece(l, h, inclusive, d, span))
                        .unwrap_or_else(|| self.unsaid_node(span)),
                ));
            }
            let at = self.end_position(v, &ord);
            let (l, h) = match (from, cuts) {
                (true, Some(d)) => (at, past(self.domain_len(d, span))),
                (true, None) => (at, self.domain_len(t.clone(), span)),
                (false, _) => (int(TK::Int(0)), if inclusive { past(at) } else { at }),
            };
            return Ok((vec![l, h, int(TK::Int(1))], t));
        }
        if !matches!(t, Ty::Int | Ty::Range(..)) {
            let shown = self.show(&t);
            let code = cpl_diag::codes::TYPE_MISMATCH;
            let msg = format!("an open range's end is an `Int` or a domain value, not `{shown}`");
            let at = self.at(given);
            let said = self.fail(at, Msg::verdict(code, msg));
            return Err(Box::new(Self::error_said(span, said)));
        }
        if !from && !positions {
            return Err(Box::new(self.no_first_value(span)));
        }
        let v = self.coerce(v, &Ty::Int, Why::Checked);
        let (l, h, last) = match from {
            true => (v, int(TK::Int(i64::MAX)), false),
            false => (int(TK::Int(0)), v, inclusive),
        };
        let step = match step {
            Some(k) => self.expr_to(k, &Ty::Int, Why::Step),
            None => int(TK::Int(1)),
        };
        Ok((vec![l, h, step, through(last, span)], Ty::Int))
    }
    /// How a range's ends give their positions, when they are values of a domain: a declared
    /// domain's value is its ordinal, and any other type's comes from its `Domain` impl or bound.
    pub(super) fn ord_ends(&self, t: &Ty, step: Option<&next::Expr>) -> Option<Ends> {
        let tr = self.rows.role_trait(Role::Positions)?;
        if step.is_some() {
            return None;
        }
        match self.shallow(t) {
            Ty::Dom(_) => Some(Ends::Dom),
            t if self.is_domain(&t) => self.domain_method(DomainOp::Ord).map(Ends::Ord),
            Ty::Param(p) if self.bound_traits(p).iter().any(|b| b.tr == tr) => {
                self.domain_method(DomainOp::Ord).map(Ends::Ord)
            }
            _ => None,
        }
    }
    /// The position of a range end `v`.
    fn end_position(&mut self, v: TExpr, ends: &Ends) -> TExpr {
        match ends {
            Ends::Ord(ord) => self.ordinal(v, ord),
            Ends::Dom => TExpr {
                span: v.span,
                kind: TK::Ordinal(Box::new(v)),
                ty: Ty::Int,
            },
        }
    }
    /// The `lo, hi, step` integers of an `Int` range.
    fn int_ends(
        &mut self,
        first: TExpr,
        hi: &next::Expr,
        inclusive: bool,
        step: Option<&next::Expr>,
        span: Span,
    ) -> Vec<TExpr> {
        let lo = self.int_end(first, Why::Checked);
        let hi = self.expr(hi, Some(&Ty::Int));
        let hi = self.int_end(hi, Why::Start(lo.span));
        let step = match step {
            Some(k) => {
                let k = self.expr(k, Some(&Ty::Int));
                self.int_end(k, Why::Step)
            }
            None => TExpr {
                kind: TK::Int(1),
                ty: Ty::Int,
                span,
            },
        };
        vec![lo, hi, step, through(inclusive, span)]
    }
    /// An `Int` range's end, step or bound. A step is only ever an `Int`, so one of another type
    /// is a plain mismatch, not ends with no `Endpoint` impl.
    fn int_end(&mut self, v: TExpr, why: Why) -> TExpr {
        let (step, v) = (matches!(why, Why::Step), self.read_end(v, &why));
        if !step && !matches!(self.shallow(&v.ty), Ty::Int | Ty::Range(..)) && !self.is_error(&v.ty)
        {
            let t = self.show(&v.ty);
            let said = match self.rows.role_trait(Role::Endpoint) {
                // Ends whose type has no `@role(endpoint)` impl make no range.
                Some(_) => {
                    let code = cpl_diag::codes::TYPE_MISMATCH;
                    let msg = format!("a range's ends cannot be `{t}`: it has no `Endpoint` impl");
                    self.fail(v.span, Msg::verdict(code, msg))
                }
                None => self.fail(v.span, Unbuilt::RangeOfEnds { ty: t }),
            };
            return Self::error_said(v.span, said);
        }
        self.coerce(v, &Ty::Int, why)
    }
    /// Std's `@role(range_literal)` fn `(lo, hi, step, through = false)` over positions of `d`.
    fn range_of(&mut self, mut args: Vec<TExpr>, d: Ty, span: Span) -> TExpr {
        if args.len() == 3 {
            args.push(through(false, span));
        }
        let r = self.marked_call(
            self.rows.role_fn(Role::RangeLiteral),
            "range_literal",
            args,
            span,
        );
        let want = match self.shallow(&r.ty) {
            Ty::Struct(id, _, sets) => Ty::Struct(id, vec![d], sets),
            t => t,
        };
        self.coerce(r, &want, Why::Checked)
    }
    /// `D.at(x)`: `Some(D(x))` when `x` is a position of `D`, else `None`.
    pub(super) fn domain_at(&mut self, d: Ty, x: TExpr, span: Span) -> TExpr {
        let opt = self.optional_ty(d.clone(), span);
        let mk = |kind, ty| TExpr { kind, ty, span };
        let tmp = self.temp("$at", Ty::Int);
        let read = || mk(TK::Var(tmp), Ty::Int);
        let has = mk(TK::DomHas(d.clone(), Box::new(read())), Ty::Bool);
        let pos = mk(
            TK::DomFrom(d.clone(), Box::new(read()), CheckKind::Domain),
            d.clone(),
        );
        let yes = self.some(pos, opt.clone());
        let none = vec![mk(TK::Bool(false), Ty::Bool), mk(TK::Unset, d)];
        let no = mk(TK::Struct(none), opt.clone());
        let pick = mk(
            TK::If(Box::new(has), Box::new(yes), Box::new(no)),
            opt.clone(),
        );
        mk(
            TK::Block(vec![TStmt::Let(tmp, x)], Some(Box::new(pick))),
            opt,
        )
    }
    /// `D.count`.
    pub(super) fn domain_len(&mut self, d: Ty, span: Span) -> TExpr {
        // A type parameter's count is its instance's: a product or library domain has its own.
        match (&d, self.domain_method(DomainOp::Count)) {
            (Ty::Struct(..) | Ty::Param(_) | Ty::Char | Ty::Bool, Some(count)) => {
                self.domain_count(d.clone(), count, span)
            }
            _ => TExpr {
                kind: TK::DomLen(d.clone()),
                ty: Ty::Int,
                span,
            },
        }
    }
    /// A domain named as a value: its whole range (R04.2.21).
    pub(super) fn domain_value(&mut self, d: Ty, span: Span) -> TExpr {
        if let Ty::Error(cause) = d {
            return Self::error_said(span, cause);
        }
        self.ord_piece(None, None, d, span)
    }
    /// `..` where a `Range<d>` is taken: `d`'s whole range, or for `Int`, which has no count,
    /// 0 to `Int.MAX`, as `..hi` starts and `lo..` ends (R01.8.4).
    pub(super) fn full_range(&mut self, d: Ty, span: Span) -> TExpr {
        if self.shallow(&d) != Ty::Int {
            return self.domain_value(d, span);
        }
        let int = |n| TExpr {
            kind: TK::Int(n),
            ty: Ty::Int,
            span,
        };
        self.range_of(vec![int(0), int(i64::MAX), int(1)], Ty::Int, span)
    }
    /// `j..i` with ends of a type that implements `Domain`, as cuts: the range of them, or, for
    /// a half-open range of cuts where a `Range<D>` is wanted, the piece of `D`'s positions
    /// between them (R04.4.1, R04.4.4).
    fn domain_range(
        &mut self,
        lo: TExpr,
        hi: &next::Expr,
        inclusive: bool,
        want: Option<&Ty>,
        ord: Ends,
        span: Span,
    ) -> (Vec<TExpr>, Ty) {
        let t = self.shallow(&lo.ty);
        let hi = self.expr(hi, Some(&t));
        // An exclusive literal end is a cut, so it may be the domain's end (R04.4.25); so is
        // any `Int` end of an integer range, whose cut before `x` is `x` (R04.4.30).
        let int_cuts = self.int_cuts(&t);
        let cut = !inclusive
            && (int_cuts || matches!(t, Ty::Dom(_)))
            && (matches!(hi.kind, TK::Int(_)) || int_cuts && self.shallow(&hi.ty) == Ty::Int);
        let hi = match cut {
            true => self.cut_ordinal(t.clone(), hi),
            false => self.coerce(hi, &t, Why::Start(lo.span)),
        };
        let cuts = self.cut_domain(&t);
        let piece = match want.map(|w| self.shallow(w)) {
            Some(Ty::Struct(_, a, _)) if a.len() == 1 && cuts == Some(self.shallow(&a[0])) => {
                Some(a[0].clone())
            }
            _ => None,
        };
        if let Some(p) = &piece {
            self.took(super::coerce::Row::Piece, &t, p);
        }
        if piece.is_some() && inclusive {
            self.closed_cuts(&t, span);
        }
        let lo = self.end_position(lo, &ord);
        let mut hi = match cut {
            true => hi,
            false => self.end_position(hi, &ord),
        };
        let int = |kind| TExpr {
            kind,
            ty: Ty::Int,
            span,
        };
        if inclusive {
            hi = int(TK::Bin(BinOp::Add, Box::new(hi), Box::new(int(TK::Int(1)))));
        }
        (vec![lo, hi, int(TK::Int(1))], piece.unwrap_or(t))
    }
    /// Whether `t` is an integer range, whose cut before `x` is the `Int` `x` (R04.4.30).
    pub(super) fn int_cuts(&self, t: &Ty) -> bool {
        match t {
            Ty::Dom(d) => self.sticky.domains[d].anonymous(),
            Ty::Range(..) => true,
            _ => false,
        }
    }
    /// `D`, when `t` is the `@role(cuts)` struct of `D`.
    pub(super) fn cut_domain(&self, t: &Ty) -> Option<Ty> {
        match self.shallow(t) {
            Ty::Struct(c, of, _) if Some(c) == self.role_structs.role_struct(Role::Cuts) => {
                of.first().map(|d| self.shallow(d))
            }
            _ => None,
        }
    }
    fn closed_cuts(&mut self, t: &Ty, span: Span) {
        let code = cpl_diag::codes::TYPE_MISMATCH;
        let shown = self.show(t);
        self.err(
            span,
            Msg::verdict(
                code,
                format!(
                    "a closed range of `{shown}` is no piece of positions: write `j..i` (R04.4.6)"
                ),
            ),
        );
    }
    /// `..c` or `c..` with `c` a cut of `d`: the piece of `d`'s positions before or after it
    /// (R04.4.8), as a `Range<D>`.
    pub(super) fn cut_piece(
        &mut self,
        lo: Option<TExpr>,
        hi: Option<TExpr>,
        through: bool,
        d: Ty,
        span: Span,
    ) -> Option<TExpr> {
        let ord = self.domain_method(DomainOp::Ord)?;
        if through {
            let t = (lo.iter().chain(&hi)).next().map(|e| e.ty.clone())?;
            self.closed_cuts(&t, span);
        }
        let lo = lo.map(|e| self.ordinal(e, &ord));
        let hi = hi.map(|e| self.ordinal(e, &ord));
        Some(self.ord_piece(lo, hi, d, span))
    }
    /// The positions of `d` with ordinals `lo..hi`, from the first or to the last when left out.
    fn ord_piece(&mut self, lo: Option<TExpr>, hi: Option<TExpr>, d: Ty, span: Span) -> TExpr {
        let int = |kind| TExpr {
            kind,
            ty: Ty::Int,
            span,
        };
        let lo = lo.unwrap_or(int(TK::Int(0)));
        let hi = hi.unwrap_or_else(|| self.domain_len(d.clone(), span));
        self.range_of(vec![lo, hi, int(TK::Int(1))], d, span)
    }
}
/// A fn of core's `Domain`: the trait, the fn's name in it, and the fn.
pub(super) type DomainFn = (decls::TraitRef, String, FnId);

impl Infer<'_> {
    /// `v + k`, `v - k` and `v - w` on positions are the `Int` arithmetic of their integers; any
    /// other operator takes `Int(v)` first (R04.3.3). Not a position's operator: `l` and `r` back.
    pub(super) fn position_arith(
        &mut self,
        op: BinOp,
        l: TExpr,
        r: TExpr,
        span: Span,
    ) -> Result<TExpr, Box<(TExpr, TExpr)>> {
        let (lp, rp) = (self.is_position(&l.ty), self.is_position(&r.ty));
        if !(lp || rp) || matches!(op, BinOp::And | BinOp::Or | BinOp::Coalesce) {
            return Err(Box::new((l, r)));
        }
        let same = rp && self.shallow(&l.ty) == self.shallow(&r.ty);
        match op {
            BinOp::Add | BinOp::Sub if lp && (!rp || op == BinOp::Sub && same) => {
                let r = if rp { self.position_int(r) } else { r };
                let l = self.position_int(l);
                Ok(self.binary(op, l, r, span))
            }
            BinOp::Add | BinOp::Sub if lp && rp => Err(Box::new((l, r))),
            _ => {
                let v = if lp { &l } else { &r };
                let name = self.show(&v.ty);
                let text = cpl_diag::msgs::check::BAD_OPERANDS_ON_A_POSITION
                    .say(&[&op.to_string(), &name]);
                let msg = Msg::verdict(cpl_diag::codes::BAD_OPERANDS, text);
                let said = self.fail_help(span, msg, self.position_alias_help(&v.ty));
                Ok(Self::error_said(span, said))
            }
        }
    }
}

/// How a range's end values give their positions.
pub(super) enum Ends {
    Ord(DomainFn),
    Dom,
}

/// The patterns `[D] k => e` names its keys with: `k`.
pub(super) fn table_keys(t: &next::TableExpr) -> Vec<next::Pattern> {
    let params = t.params().map(|p| p.lambda_params()).unwrap_or_default();
    params.into_iter().map(|p| p.pattern).collect()
}

/// Whether a range's `hi` is its last position (`..=`) or the one past it (`..`).
pub(super) fn through(last: bool, span: Span) -> TExpr {
    TExpr {
        kind: TK::Bool(last),
        ty: Ty::Bool,
        span,
    }
}
