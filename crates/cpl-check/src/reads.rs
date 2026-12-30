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
        let Ty::Struct(h, ..) = self.shallow(&e.ty) else {
            return Err(Box::new(e));
        };
        let Some(f) = self.marks.coercion(h, None, false) else {
            return Err(Box::new(e));
        };
        let to = self.new_ty(VarKind::TypeArg(Generic::Fn(f), 0), e.span);
        Ok(self.coerce_by(f, e, &to))
    }
    /// Whether `t` is a struct with a `@coerce` fn to a type no struct heads.
    pub(super) fn reads_by_coerce(&self, t: &Ty) -> bool {
        matches!(self.shallow_ref(t), Ty::Struct(h, ..) if self.marks.coercion(*h, None, false).is_some())
    }
    /// Whether `t` is a struct that reads as another type and has no impl of `op`'s trait.
    fn reads_through_at(&self, op: &str, binary: bool, t: &Ty) -> bool {
        let t = self.zonk(t);
        let lacks = |tr: TraitId| !self.impls().has_impl(&t, tr);
        self.reads_by_coerce(&t) && (self.op_trait_of(op, binary)).is_none_or(lacks)
    }
    /// The `@operator(text)` trait, binary or prefix.
    fn op_trait_of(&self, text: &str, binary: bool) -> Option<TraitId> {
        let traits = self.rows.operator_traits(self.syms.get(text)?);
        traits.into_iter().find(|&tr| {
            (self.rows.operator_method(tr))
                .is_some_and(|(_, m)| self.items.f(m).params.len() == usize::from(binary))
        })
    }
    /// `l op r`'s operands lifted beside each other, a struct with no impl of the operator's
    /// trait read through its `@coerce` fn; the right one too when the left takes the operator
    /// no other way.
    pub(super) fn read_beside(&mut self, op: BinOp, l: TExpr, r: TExpr) -> (TExpr, TExpr) {
        let (l, r) = self.lift_beside(op, l, r);
        let text = op.to_string();
        let l_reads = self.reads_through_at(&text, true, &l.ty);
        let l_has = !l_reads && self.declares_operators(&l.ty);
        let r_reads = !l_has && self.reads_through_at(&text, true, &r.ty);
        if !l_reads && !r_reads {
            return (l, r);
        }
        let l = if l_reads { self.read(l) } else { l };
        let r = if r_reads { self.read(r) } else { r };
        self.lift_beside(op, l, r)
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
    pub(super) fn read_compared(&mut self, l: TExpr, r: TExpr) -> (TExpr, TExpr) {
        let (lt, rt) = (self.zonk(&l.ty), self.zonk(&r.ty));
        if reads_across(&lt, &rt) && self.reads_by_coerce(&lt) {
            (self.read(l), r)
        } else if reads_across(&rt, &lt) && self.reads_by_coerce(&rt) {
            (l, self.read(r))
        } else {
            (l, r)
        }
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
        if !reads_across(have, want_s) {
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
        let (v, t) = self.trial(|cx| {
            let v = cx.unwrapped(recv.clone()).ok()?;
            let vt = cx.recv_ty(&v.ty);
            let has = cx.member_named(&vt, name.sym).is_some() || cx.extension(&vt, name).is_some();
            has.then_some(v)
        });
        if let Some(v) = v.filter(|_| !self.sink.said_since(t.mark.said)) {
            self.commit(t);
            return self.member_on(v, name, call, span, want, written_targs);
        }
        self.discard(t);
        self.no_member(recv.span, &rt, name, call, span)
    }
    fn read(&mut self, e: TExpr) -> TExpr {
        self.unwrapped(e).unwrap_or_else(|e| *e)
    }
}

/// Whether a `have` struct may read as `want` through its `@coerce` fn: `want` is another,
/// known type.
fn reads_across(have: &Ty, want: &Ty) -> bool {
    matches!(have, Ty::Struct(..))
        && !matches!(want, Ty::Var(_) | Ty::Error(_))
        && !matches!((have, want), (Ty::Struct(h, ..), Ty::Struct(w, ..)) if h == w)
}
