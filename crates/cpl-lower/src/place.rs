//! Places, and the order operands are read in: what a value is read from, when an operand
//! is saved before a later one runs, and how an argument is passed.
use super::*;

impl Lw<'_> {
    /// Makes an impure expression a statement of its own and returns a read of its result.
    pub(super) fn spill(&mut self, e: Expr<Ty>, out: &mut Vec<Stmt<Ty>>) -> Expr<Ty> {
        if pure(&e) {
            return e;
        }
        let t = self.temp(e.ty.clone());
        let (ty, site) = (e.ty.clone(), e.site);
        out.push(Stmt::Let(t, e));
        Expr {
            site,
            kind: EK::Copy(Place::Local(t)),
            ty,
        }
    }
    pub(super) fn effect(&mut self, e: Expr<Ty>, out: &mut Vec<Stmt<Ty>>) {
        if !pure(&e) {
            out.push(Stmt::Expr(e));
        }
    }
    /// Starts lowering operands left to right (`push`). If a later one needs statements,
    /// earlier non-constant ones are saved first, so they are read before those statements run.
    pub(super) fn seq_start(&mut self) -> Seq {
        let id = self.seqs;
        self.seqs += 1;
        Seq {
            id,
            done: Vec::new(),
            fixed: Vec::new(),
        }
    }
    /// Lowers the next operand of `s` with `lower`, and gives the slot its value is taken from.
    pub(super) fn push(
        &mut self,
        s: &mut Seq,
        e: &TExpr,
        out: &mut Vec<Stmt<Ty>>,
        lower: impl Fn(&mut Self, &TExpr, &mut Vec<Stmt<Ty>>) -> Expr<Ty>,
    ) -> Slot {
        let mut tail = Vec::new();
        let v = lower(self, e, &mut tail);
        let v = self.spill(v, &mut tail);
        // Statements that only compute (arithmetic, a check) cannot write what an
        // earlier operand reads, so that operand stays a read of its place and is
        // not copied. A call can, so the operand is saved.
        if !tail.iter().all(writes_nothing) {
            for (operand, fixed) in s.done.iter_mut().zip(&mut s.fixed) {
                let Some(d) = operand.as_mut().filter(|_| !*fixed) else {
                    continue;
                };
                // A place that may be viewed stays passed: ownership takes the saved
                // copy only where the call also writes the place.
                if let EK::Pass(_, true, _) = d.kind {
                    let t = self.temp(d.ty.clone());
                    out.push(Stmt::Let(t, d.clone()));
                } else {
                    let t = self.temp(d.ty.clone());
                    let ty = d.ty.clone();
                    let old = std::mem::replace(
                        d,
                        Expr {
                            site: 0,
                            kind: EK::Copy(Place::Local(t)),
                            ty,
                        },
                    );
                    out.push(Stmt::Let(t, old));
                    // Later operands cannot name this private snapshot.
                    *fixed = true;
                }
            }
        }
        out.extend(tail);
        // A binding nothing can write reads the same after any call, so it is not saved.
        let immutable = matches!(e.kind, TK::Var(VarRef::Local(l))
            if !self.body.var_locals.get(l).copied().unwrap_or(true));
        s.fixed.push(immutable || constant(&v));
        s.done.push(Some(v));
        Slot {
            seq: s.id,
            i: s.done.len() - 1,
        }
    }
    /// `es` lowered in order (`push`), one value each.
    pub(super) fn seq<const N: usize>(
        &mut self,
        es: [&TExpr; N],
        out: &mut Vec<Stmt<Ty>>,
    ) -> [Expr<Ty>; N] {
        let mut s = self.seq_start();
        let slots = es.map(|e| self.push(&mut s, e, out, Self::expr));
        let mut done = s.finish();
        slots.map(|slot| done.take(slot))
    }
    pub(super) fn place(&mut self, e: &TExpr, out: &mut Vec<Stmt<Ty>>) -> Place<Ty> {
        match &e.kind {
            TK::Var(v) => self.var(*v),
            TK::Field(b, i) => Place::Field(Box::new(self.place(b, out)), *i),
            TK::Walked(b, w) => Place::Walked(cpl_ir::ir::Walks, Box::new(self.place(b, out)), *w),
            TK::Payload(b, i) => Place::Variant(Box::new(self.place(b, out)), *i),
            TK::Unwrapped(b) => {
                let p = self.place(b, out);
                let site = self.site(e.span);
                self.checking(CheckKind::Unwrap, out, |lw, out| {
                    let flag = Expr {
                        site: 0,
                        kind: EK::Copy(Place::Field(Box::new(p.clone()), 0)),
                        ty: Ty::Bool,
                    };
                    let cond = lw.spill(flag, out);
                    out.push(Stmt::Check {
                        kind: CheckKind::Unwrap,
                        cond,
                        msg: "the value is None".to_string(),
                        site,
                    });
                });
                Place::Field(Box::new(p), 1)
            }
            TK::Slot(b, i) => {
                let iv = self.expr(i, out);
                let t = self.temp(Ty::Int);
                out.push(Stmt::Let(t, iv));
                Place::Slot(Box::new(self.place(b, out)), t)
            }
            _ => {
                let start = out.len();
                let v = self.expr(e, out);
                // A call already spilled its result. Project directly from that
                // slot so ownership can keep a lent result through the projection.
                if let (EK::Copy(Place::Local(l)), Some(Stmt::Let(t, result))) =
                    (&v.kind, out[start..].last())
                {
                    if l == t && matches!(result.kind, EK::Call(..)) {
                        return Place::Local(*l);
                    }
                }
                let t = self.temp(v.ty.clone());
                out.push(Stmt::Let(t, v));
                Place::Local(t)
            }
        }
    }
    pub(super) fn args(
        &mut self,
        recv: Option<&TArg>,
        args: &[TArg],
        out: &mut Vec<Stmt<Ty>>,
    ) -> Vec<Arg<Ty>> {
        let mut s = self.seq_start();
        let pending = self.args_into(&mut s, recv, args, out);
        self.pass_args(&mut s.finish(), pending, out)
    }
    /// Pushes the by-value arguments into `s`, in order; a lent one waits for `pass_args`.
    pub(super) fn args_into<'e>(
        &mut self,
        s: &mut Seq,
        recv: Option<&'e TArg>,
        args: &'e [TArg],
        out: &mut Vec<Stmt<Ty>>,
    ) -> Vec<Pending<'e>> {
        (recv.into_iter().chain(args))
            .map(|a| match a {
                TArg::Value(mode, v) => Pending::Value(*mode, self.push(s, v, out, Self::operand)),
                TArg::Mut(p) => Pending::Lend(p),
            })
            .collect()
    }
    /// The arguments `args_into` pushed: lent places lower after every value.
    pub(super) fn pass_args(
        &mut self,
        done: &mut Sequenced,
        pending: Vec<Pending>,
        out: &mut Vec<Stmt<Ty>>,
    ) -> Vec<Arg<Ty>> {
        (pending.into_iter())
            .map(|a| match a {
                Pending::Value(mode, s) => Arg::Value(Passed(mode, done.take(s))),
                Pending::Lend(p) => Arg::Lend(self.place(p, out)),
            })
            .collect()
    }
    /// A copy of `p` in a temp of its own, read from that temp.
    fn saved(&mut self, p: Place<Ty>, ty: Ty, site: Site, out: &mut Vec<Stmt<Ty>>) -> Expr<Ty> {
        let saved = self.temp(ty.clone());
        let copy = Expr {
            site: 0,
            kind: EK::Pass(p, false, site),
            ty: ty.clone(),
        };
        out.push(Stmt::Let(saved, copy));
        Expr {
            site,
            kind: EK::Copy(Place::Local(saved)),
            ty,
        }
    }
    /// A by-value argument. A heap one that is a place is passed (`EK::Pass`): after link,
    /// ownership makes it a view from when the call starts (R11), or a copy in its turn where
    /// the call also writes it (R4). A type parameter could be plain or heap, so it is not viewed.
    pub(super) fn operand(&mut self, v: &TExpr, out: &mut Vec<Stmt<Ty>>) -> Expr<Ty> {
        let generic = matches!(v.ty, Ty::Param(_));
        let viewable = matches!(
            v.kind,
            TK::Var(_) | TK::Field(..) | TK::Walked(..) | TK::Payload(..) | TK::Unwrapped(_)
        );
        if !(viewable || matches!(v.kind, TK::Slot(..)))
            || !generic && v.ty.copied(&cpl_items::fields::fields(self.items))
        {
            return self.expr(v, out);
        }
        let site = self.site(v.span);
        let p = self.place(v, out);
        Expr {
            site: 0,
            kind: EK::Pass(p, viewable && !generic, site),
            ty: v.ty.clone(),
        }
    }
    /// Read a named receiver once. Its heap fields are arguments to the getter,
    /// so ownership can lend them for the call.
    pub(super) fn positional(&mut self, e: &TExpr, x: &TExpr, out: &mut Vec<Stmt<Ty>>) -> Expr<Ty> {
        let site = self.site(e.span);
        let source = self.place(x, out);
        let Ty::Struct(_, parts, _) = &e.ty else {
            unreachable!()
        };
        let fields = parts
            .iter()
            .enumerate()
            .map(|(i, ty)| {
                let field = Place::Field(Box::new(source.clone()), i);
                let kind = if ty.copied(&cpl_items::fields::fields(self.items)) {
                    EK::Copy(field)
                } else {
                    EK::Pass(field, true, site)
                };
                Expr {
                    kind,
                    ty: ty.clone(),
                    site,
                }
            })
            .collect();
        Expr {
            kind: EK::MakeStruct(fields),
            ty: e.ty.clone(),
            site,
        }
    }
    // A value read before any place is written (R01.6.4): a copy taken here, never a
    // view, since the writes that follow change its place. A call's heap result may
    // lend its arguments, so it is saved as a copy of the temp that holds it.
    pub(super) fn owned(&mut self, x: &TExpr, out: &mut Vec<Stmt<Ty>>) -> Expr<Ty> {
        let heap = !x.ty.copied(&cpl_items::fields::fields(self.items));
        match self.operand(x, out) {
            Expr {
                kind: EK::Pass(p, true, s),
                site,
                ty,
            } => Expr {
                kind: EK::Pass(p, false, s),
                site,
                ty,
            },
            Expr {
                kind: EK::Copy(p),
                site,
                ty,
            } if heap => self.saved(p, ty, site, out),
            v @ Expr {
                kind: EK::Call(..), ..
            } if heap => {
                let (ty, site) = (v.ty.clone(), v.site);
                let t = self.temp(ty.clone());
                out.push(Stmt::Let(t, v));
                self.saved(Place::Local(t), ty, site, out)
            }
            v => v,
        }
    }
}

/// Operands being lowered in order (`Lw::push`), each value kept until the last is pushed.
pub(super) struct Seq {
    id: u32,
    done: Vec<Option<Expr<Ty>>>,
    fixed: Vec<bool>,
}

/// Where `Lw::push` put one operand's value; taken once, from its own `Seq`.
pub(super) struct Slot {
    seq: u32,
    i: usize,
}

/// A finished `Seq`: its values, each taken by its `Slot`.
pub(super) struct Sequenced {
    id: u32,
    done: Vec<Option<Expr<Ty>>>,
}

/// An argument `Lw::args_into` has seen: a value pushed, or a place lent after every value.
pub(super) enum Pending<'e> {
    Value(ByValue, Slot),
    Lend(&'e TExpr),
}

impl Seq {
    pub(super) fn finish(self) -> Sequenced {
        Sequenced {
            id: self.id,
            done: self.done,
        }
    }
}

impl Sequenced {
    pub(super) fn take(&mut self, s: Slot) -> Expr<Ty> {
        debug_assert_eq!(
            s.seq, self.id,
            "a slot is taken from the Seq it was pushed to"
        );
        self.done[s.i]
            .take()
            .expect("a slot is made once per pushed value and taken once")
    }
}

pub(super) fn writes_nothing<T: IrStage>(s: &Stmt<T>) -> bool {
    fn quiet<T: IrStage>(e: &Expr<T>) -> bool {
        match &e.kind {
            EK::Intr(i, args, _) => {
                !i.effectful()
                    && args
                        .iter()
                        .all(|a| matches!(a, Arg::Value(v) if quiet(v.as_ref())))
            }
            _ => pure(e),
        }
    }
    match s {
        Stmt::Let(_, e) => quiet(e),
        Stmt::Check { .. } => true,
        // A check each instance keeps or drops writes what its arms write.
        Stmt::If(
            Expr {
                kind: EK::Kept(..), ..
            },
            on,
            off,
        ) => on.iter().chain(off).all(writes_nothing),
        _ => false,
    }
}

/// A literal aggregate, including an absent value's unset payload, reads no place.
fn constant<T: IrStage>(e: &Expr<T>) -> bool {
    if let EK::MakeStruct(fields) = &e.kind {
        return fields.iter().all(constant);
    }
    matches!(
        e.kind,
        EK::Int(_) | EK::F64(_) | EK::Bool(_) | EK::Unit | EK::Intr(Intr::Unset, _, _)
    )
}
