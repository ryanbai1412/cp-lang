//! A struct whose `@coerce` fn reads it as a type no struct heads, a scalar or a type
//! parameter, reads as that type at a member, an operator or a slot it does not fit itself
//! (R06.4.12, decision 750).
use super::call::CallArg;
use super::resolved::Called;
use super::*;

impl Infer<'_> {
    /// `e` read through its struct's `@coerce` fn to a type no struct heads, when it has one:
    /// one step, at a member or an operator the struct lacks.
    pub(super) fn unwrapped(&mut self, e: TExpr) -> Result<TExpr, Box<TExpr>> {
        if let Some((tr, to)) = self.reads_as_bound(&e.ty) {
            return Ok(self.read_by_bound(tr, e, to));
        }
        let Ty::Struct(h, ..) = self.shallow(&e.ty) else {
            return Err(Box::new(e));
        };
        let Some(f) = self.marks.coercion(h, None, false) else {
            return Err(Box::new(e));
        };
        let to = self.new_ty(VarKind::TypeArg(Generic::Fn(f), 0), e.span);
        let v = self.coerce_by(f, e, &to);
        // What it reads as is loaded: a range-typed value reads as an `Int` (R06.4.12).
        let ranged = matches!(
            self.shallow(&v.ty),
            Ty::Range(..) | Ty::RangeOf(_) | Ty::RangeTo(..)
        );
        Ok(match ranged {
            true => self.coerce(v, &Ty::Int, Why::Checked),
            false => v,
        })
    }
    /// A range's end that is no endpoint, read through its struct's `@coerce` fn:
    /// `a.max()!..=a.sum()` ranges over values (R06.4.12). A step is never read through.
    pub(super) fn read_end(&mut self, v: TExpr, why: &super::why::Why) -> TExpr {
        match !matches!(why, super::why::Why::Step) && self.reads_by_coerce(&v.ty) {
            true => self.read(v),
            false => v,
        }
    }
    /// What a tuple pattern `p` opens `v` as: a struct that reads as another type opens as that
    /// type, never by its fields (R02.5.5, decision 805).
    pub(super) fn opened_as(&mut self, p: &next::Pattern, v: TExpr) -> TExpr {
        let next::Pattern::Tuple(tuple) = p else {
            return v;
        };
        // An open parameter gets its shape from the pattern. Leave the
        // elements open for the body and later arguments (R08.1.2).
        if matches!(self.shallow_ref(&v.ty), Ty::Var(_)) {
            let n = tuple.patterns().count();
            if let Some(d) = self.shapes.tuple(n) {
                let fields = (0..n)
                    .map(|_| self.new_ty(VarKind::Lambda, v.span))
                    .collect();
                self.guide(&v.ty, &Ty::Struct(d, fields, Vec::new()));
            }
            return v;
        }
        match self.reads_by_coerce(&v.ty) {
            true => self.read(v),
            false => v,
        }
    }
    /// What `for` walks `v` as: a struct with no walk of its own that reads as another type
    /// walks as that type (R06.4.12).
    pub(super) fn walked_as(&mut self, v: TExpr) -> TExpr {
        let t = self.zonk(&v.ty);
        let iteration = self.rows.role_trait(Role::Iteration);
        let walks = iteration.is_some_and(|tr| self.impls().has_impl(&t, tr));
        match !walks && self.reads_by_coerce(&t) {
            true => self.read(v),
            false => v,
        }
    }
    /// What `T(v)` converts: a struct with no conversion of its own that reads as another type
    /// converts as that type (R06.4.12).
    pub(super) fn converted_as(&mut self, v: TExpr) -> TExpr {
        let t = self.zonk(&v.ty);
        let convert = self.rows.role_trait(Role::Convert);
        let own = convert.is_some_and(|tr| self.impls().has_impl(&t, tr));
        match !own && self.reads_by_coerce(&t) {
            true => self.read(v),
            false => v,
        }
    }
    /// What a `var` with no written type holds: a struct that reads as another type holds as
    /// that type, so the `var` takes plain values later (R06.4.12, decision 806).
    pub(super) fn held_as(&mut self, v: TExpr, var: bool) -> TExpr {
        match var && self.reads_by_coerce(&v.ty) {
            true => self.read(v),
            false => v,
        }
    }
    /// What a value given where an open type is wanted, a type parameter's to infer, is: a
    /// struct that reads as another type gives that type, so `h(a.max()!)` takes the value
    /// (R06.4.12, decision 810).
    /// An open lambda result `v`, checked as `inner`, read as its value where no `return` gave
    /// the result one, or else kept as `ret` (decision 814).
    pub(super) fn read_result(&mut self, v: TExpr, inner: &Ty, ret: &Ty) -> TExpr {
        if !self.b.env.ret.2 && !matches!(v.kind, TK::Var(_)) {
            return self.read_at_open(v, ret);
        }
        self.guide(inner, ret);
        v
    }
    /// An optional one reads as an optional of the value: `opt(xs.first)` (decision 814).
    pub(super) fn read_at_open(&mut self, v: TExpr, want: &Ty) -> TExpr {
        let open = |cx: &Self, t: &Ty| matches!(cx.shallow_ref(t), Ty::Var(_));
        if !open(self, want) && !self.optional_of(want).is_some_and(|w| open(self, &w)) {
            return v;
        }
        if self.reads_by_coerce(&v.ty) {
            return self.read(v);
        }
        match self.optional_of(&v.ty) {
            Some(p) if self.reads_by_coerce(&p) => self.read_maybe(v, Some(p)),
            Some(_) | None => v,
        }
    }
    /// `l ?? r` whose fallback is what `l`'s payload reads as, not the payload: `l` read through
    /// its `@coerce` fn, so `xs.first ?? 0` over `Mod`s gives a `Mod` (R06.4.12).
    pub(super) fn read_for_fallback(&mut self, l: TExpr, payload: Ty, to: Ty) -> (TExpr, Ty, Ty) {
        if to == payload || !self.reads_by_coerce(&payload) {
            return (l, payload, to);
        }
        let l = self.read_maybe(l, Some(payload.clone()));
        match self.optional_of(&l.ty) {
            Some(p) => (l, p.clone(), p),
            None => (l, payload, to),
        }
    }
    /// Whether `t` is a struct with a `@coerce` fn to a type no struct heads.
    pub(super) fn reads_by_coerce(&self, t: &Ty) -> bool {
        matches!(self.shallow_ref(t), Ty::Struct(h, ..) if self.marks.coercion(*h, None, false).is_some())
            || self.reads_as_bound(t).is_some()
    }
    /// Whether `have` may read as another, known `want`: a struct through its `@coerce` fn, or a
    /// parameter through its `@role(reads_as)` bound at `want`.
    pub(super) fn reads_over(&self, have: &Ty, want: &Ty) -> bool {
        reads_across(have, want)
            || (self.reads_as_bound(have)).is_some_and(|(_, to)| self.zonk(&to) == self.zonk(want))
    }
    /// What a type parameter bounded by the `@role(reads_as)` trait at another type reads as:
    /// `S.Hit` declared `type Hit: ReadsAs<T>` reads as `T` in generic code (R07.9.9).
    fn reads_as_bound(&self, t: &Ty) -> Option<(TraitId, Ty)> {
        let Ty::Param(i) = self.shallow_ref(t) else {
            return None;
        };
        let tr = self.rows.role_trait(Role::ReadsAs)?;
        (self.bound_traits(*i).into_iter())
            .filter(|b| b.tr == tr)
            .find_map(|b| b.args.first().filter(|a| **a != Ty::Param(*i)).cloned())
            .map(|to| (tr, to))
    }
    /// `e` read by its bound's one fn of trait `tr`, as a `to`.
    fn read_by_bound(&mut self, tr: TraitId, e: TExpr, to: Ty) -> TExpr {
        let span = e.span;
        let Some((m, f)) = self
            .items
            .t(tr)
            .methods
            .iter()
            .next()
            .map(|(m, f)| (*m, *f))
        else {
            return e;
        };
        let method = self.items.text(m).to_string();
        self.reach(f);
        let r = decls::TraitRef {
            tr,
            args: vec![to.clone()],
        };
        let at = self.b.item.at(span);
        (self.b.close.obligations).push((e.ty.clone(), r.clone(), at, Origin::Convert));
        let kind = TK::CallTrait {
            ctx: self.trait_ctx(r.tr, &method),
            tr: r,
            method: Sym::of(&method),
            self_ty: Box::new(e.ty.clone()),
            targs: Box::default(),
            sets: Box::default(),
            recv: Some(Box::new(TArg::Value(e))),
            args: Vec::new(),
        };
        TExpr { kind, ty: to, span }
    }
    /// Whether `t` is a struct that reads as another type and has no impl of `op`'s trait.
    fn reads_through_at(&self, op: &str, binary: bool, t: &Ty) -> bool {
        let t = self.zonk(t);
        let lacks = |tr: TraitId| match self.shallow_ref(&t) {
            Ty::Param(i) => !self.bound_traits(*i).iter().any(|b| b.tr == tr),
            t => !self.impls().has_impl(t, tr),
        };
        self.reads_by_coerce(&t) && (self.op_trait_of(op, binary)).is_none_or(lacks)
    }
    /// The `@operator(text)` trait, binary or prefix.
    pub(super) fn op_trait_of(&self, text: &str, binary: bool) -> Option<TraitId> {
        let traits = self.rows.operator_traits(self.syms.get(text)?);
        traits.into_iter().find(|&tr| {
            (self.rows.operator_method(tr))
                .is_some_and(|(_, m)| self.items.f(m).params.len() == usize::from(binary))
        })
    }
    /// Read through `@coerce` where the operator is missing (R06.4.12).
    /// For lifted arithmetic, read the payload before lifting its neighbour:
    /// `1 + xs.max()` needs `?Int`, not a conversion from 1 to an entry.
    pub(super) fn read_beside(&mut self, op: BinOp, l: TExpr, r: TExpr) -> (TExpr, TExpr) {
        let (l, r) = self.operator_windows(op, l, r);
        // An ordinary operator may take an integer by FromInt before either side reads.
        let (l, r) = self.int_beside(op, l, r);
        let (left, right) = (self.optional_of(&l.ty), self.optional_of(&r.ty));
        let lifted = left.is_some() || right.is_some();
        let reads = |ty: &Ty| self.reads_through_at(op.spelling(), true, ty);
        let read_left = reads(left.as_ref().unwrap_or(&l.ty));
        let defer_right = !lifted && !read_left && self.declares_operators(&l.ty);
        let read_right = !defer_right && reads(right.as_ref().unwrap_or(&r.ty));
        // An explicit operator on the original pair wins over reading a payload.
        if lifted && self.declares_operators(&l.ty) && self.takes_pair(op, &l.ty, &r.ty) {
            return (l, r);
        }
        let l = if read_left {
            self.read_maybe(l, left)
        } else {
            l
        };
        let r = if read_right {
            self.read_maybe(r, right)
        } else {
            r
        };
        if self.lifts_beside(op, &l.ty, &r.ty) {
            return (self.coerce(l, &r.ty, Why::Beside(r.span)), r);
        }
        if read_left || read_right {
            return self.int_beside(op, l, r);
        }
        (l, r)
    }
    /// Use a lent window only when the operator accepts it. A direct impl
    /// (including one taking a slice as a sequence) keeps the original keys.
    fn operator_windows(&mut self, op: BinOp, l: TExpr, r: TExpr) -> (TExpr, TExpr) {
        match (self.window_read(&l.ty), self.window_read(&r.ty)) {
            (None, None) => (l, r),
            _ if self.takes_pair(op, &l.ty, &r.ty) => (l, r),
            (Some((f, src)), _) if self.takes_pair(op, &src, &r.ty) => {
                (self.coerce_by(f, l, &src), r)
            }
            (_, Some((g, rhs))) if self.takes_pair(op, &l.ty, &rhs) => {
                (l, self.coerce_by(g, r, &rhs))
            }
            (Some((f, src)), Some((g, rhs))) if self.takes_pair(op, &src, &rhs) => {
                (self.coerce_by(f, l, &src), self.coerce_by(g, r, &rhs))
            }
            (Some(_), _) | (None, Some(_)) => (l, r),
        }
    }
    fn takes_pair(&self, op: BinOp, l: &Ty, r: &Ty) -> bool {
        let Some(tr) = self.op_trait_of(op.spelling(), true) else {
            return false;
        };
        let takes = decls::TraitRef {
            tr,
            args: vec![self.zonk(r)],
        };
        self.impls().holds(&self.zonk(l), &takes)
    }
    /// A prefix operator's operand, read through its `@coerce` fn when it lacks the operator.
    pub(super) fn read_prefix(&mut self, op: UnOp, v: TExpr) -> TExpr {
        if self.reads_through_at(&op.to_string(), false, &v.ty) {
            self.read(v)
        } else {
            v
        }
    }
    /// Compared operands: one that reads as another type meets one of that type through it.
    /// The right side of a comparison, checked beside `prev`. Beside an optional that reads as
    /// `?T`, it keeps its own type: `a.min() == Some(1)`.
    pub(super) fn compared_side(&mut self, prev: &TExpr, rhs: &next::Expr) -> TExpr {
        let pt = self.zonk(&prev.ty);
        let want = if self.reads_by_coerce(&pt) {
            self.new_ty(VarKind::Element, prev.span)
        } else if self
            .optional_of(&pt)
            .is_some_and(|i| self.reads_by_coerce(&i))
        {
            let any = self.new_ty(VarKind::Element, prev.span);
            self.optional_ty(any, prev.span)
        } else {
            prev.ty.clone()
        };
        self.expr_for(rhs, Some(Want::new(&want, Why::Beside(prev.span))))
    }
    /// Under `?` too: `a.max() == Some(3)` reads the optional entry as an optional value.
    pub(super) fn read_compared(&mut self, l: TExpr, r: TExpr) -> (TExpr, TExpr) {
        let (lt, rt) = (self.zonk(&l.ty), self.zonk(&r.ty));
        let (lo, ro) = (self.optional_of(&lt), self.optional_of(&rt));
        let lb = lo.clone().unwrap_or(lt);
        let rb = ro.clone().unwrap_or(rt);
        if self.reads_over(&lb, &rb) && self.reads_by_coerce(&lb) {
            (self.read_maybe(l, lo), r)
        } else if self.reads_over(&rb, &lb) && self.reads_by_coerce(&rb) {
            (l, self.read_maybe(r, ro))
        } else {
            (l, r)
        }
    }
    /// `e` read through its `@coerce` fn, under its `?` when `inner` is its payload.
    pub(super) fn read_maybe(&mut self, e: TExpr, inner: Option<Ty>) -> TExpr {
        let Some(inner) = inner else {
            return self.read(e);
        };
        let span = e.span;
        let mk = |kind, ty| TExpr { kind, ty, span };
        let (hold, flag, val) = self.opened(e, inner);
        let v = self.read(val);
        let vt = v.ty.clone();
        let ty = self.optional_ty(vt.clone(), span);
        let yes = self.some(v, ty.clone());
        let none = vec![mk(TK::Bool(false), Ty::Bool), mk(TK::Unset, vt)];
        let no = mk(TK::Struct(none), ty.clone());
        let pick = mk(
            TK::If(Box::new(flag), Box::new(yes), Box::new(no)),
            ty.clone(),
        );
        mk(TK::Block(hold, Some(Box::new(pick))), ty)
    }
    /// The conversion row of a struct that reads as another type: through its `@coerce` fn
    /// when the value read fits `want`.
    pub(super) fn read_row(
        &mut self,
        have: &Ty,
        e: TExpr,
        want_s: &Ty,
        want: Want,
    ) -> Result<TExpr, Box<TExpr>> {
        // Under `?` too: `let m: ?Int = a.min()` reads the optional entry as an optional value.
        if let (Some(hi), Some(wi)) = (self.optional_of(have), self.optional_of(want_s)) {
            let (hi, wi) = (self.zonk(&hi), self.zonk(&wi));
            if self.reads_over(&hi, &wi) && self.reads_by_coerce(&hi) {
                let v = self.read_maybe(e, Some(hi));
                return Ok(self.coerce(v, want.ty, want.why));
            }
            return Err(Box::new(e));
        }
        if !self.reads_over(have, want_s) {
            return Err(Box::new(e));
        }
        let (v, t) = self.trial(|cx| {
            let v = cx.unwrapped(e.clone()).ok()?;
            Some(cx.coerce(v, want.ty, want.why))
        });
        if let Some(v) = v.filter(|_| !self.sink.said_since(t.mark.said)) {
            self.commit(t);
            return Ok(v);
        }
        self.discard(t);
        Err(Box::new(e))
    }
    /// `recv.name` on a struct with no member `name`: the member of the type it reads as, when
    /// that type has one, else the missing member said.
    pub(super) fn member_read_as(
        &mut self,
        recv: TExpr,
        name: Called,
        call: Option<&[CallArg]>,
        span: Span,
        want: Option<&Ty>,
        written_targs: &[Ty],
    ) -> TExpr {
        let rt = self.recv_ty(&recv.ty);
        if call.is_none() && written_targs.is_empty() {
            if let Some(tuple) = self.positional_getter(&rt, name) {
                return self.record_getter(recv, &rt, tuple, name, span);
            }
        }
        let (v, t) = self.trial(|cx| {
            let v = cx.unwrapped(recv.clone()).ok()?;
            let vt = cx.recv_ty(&v.ty);
            // A type parameter's members come from its bounds, which `member_on` searches.
            let has = matches!(vt, Ty::Param(_))
                || cx.member_named(&vt, name.sym).is_some()
                || cx.extension(&vt, name).is_some();
            has.then_some(v)
        });
        if let Some(v) = v.filter(|_| !self.sink.said_since(t.mark.said)) {
            self.commit(t);
            return self.member_on(v, name, call, span, want, written_targs);
        }
        self.discard(t);
        self.no_member(recv.span, &rt, name, call, span)
    }
    /// Whether `recv`, a struct that reads as a type no struct heads, reads as one with member
    /// `name`, which then wins over the struct's own: `stack.last!.val` is the element's `val`
    /// when it has one, as a tuple pattern opens the element (decisions 805, 808).
    pub(super) fn value_has(&mut self, recv: &TExpr, name: Called) -> bool {
        if !matches!(self.shallow_ref(&recv.ty), Ty::Struct(..)) || !self.reads_by_coerce(&recv.ty)
        {
            return false;
        }
        let (has, t) = self.trial(|cx| {
            let v = cx.unwrapped(recv.clone()).ok()?;
            let vt = cx.recv_ty(&v.ty);
            Some(cx.member_named(&vt, name.sym).is_some() || cx.extension(&vt, name).is_some())
        });
        let said = self.sink.said_since(t.mark.said);
        self.discard(t);
        has == Some(true) && !said
    }
    /// A tuple or struct literal whose parts read as the wanted type's: `road[u, a]` with `a`
    /// an entry reads `a` as its value (R06.4.12).
    pub(super) fn read_parts(
        &mut self,
        e: TExpr,
        have: &Ty,
        want_s: &Ty,
    ) -> Result<TExpr, Box<TExpr>> {
        let (TK::Struct(parts), Ty::Struct(d1, t1, _), Ty::Struct(d2, t2, s2)) =
            (&e.kind, have, want_s)
        else {
            return Err(Box::new(e));
        };
        let reads = t1.iter().zip(t2).any(|(a, b)| {
            let (a, b) = (self.zonk(a), self.zonk(b));
            a != b && self.reads_by_coerce(&a) && self.reads_over(&a, &b)
        });
        if d1 != d2 || !reads {
            return Err(Box::new(e));
        }
        let fields = self.items.s(*d1).fields.clone();
        let to = Subst { tys: t2, sets: s2 };
        let parts = (parts.iter().zip(&fields))
            .map(|(p, (_, fty))| self.coerce(p.clone(), &to.ty(fty), Why::Checked))
            .collect();
        Ok(TExpr {
            kind: TK::Struct(parts),
            ty: want_s.clone(),
            span: e.span,
        })
    }
    pub(super) fn read(&mut self, e: TExpr) -> TExpr {
        self.unwrapped(e).unwrap_or_else(|e| *e)
    }
}

/// Whether a `have` struct may read as `want` through its `@coerce` fn: `want` is another,
/// known type.
pub(super) fn reads_across(have: &Ty, want: &Ty) -> bool {
    matches!(have, Ty::Struct(..))
        && !matches!(want, Ty::Var(_) | Ty::Error(_))
        && !matches!((have, want), (Ty::Struct(h, ..), Ty::Struct(w, ..)) if h == w)
}
