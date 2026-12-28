//! A region statement: a call that runs a body per element, and the local the body binds.
use super::*;

impl Lw<'_> {
    /// The local a region's bound variable is: for a lend it stands for the callee's place.
    /// A refusal is placed at the region's node, `span`.
    pub(super) fn region_local(&mut self, var: &VarRef, span: Span) -> usize {
        // The bound variable is always a local of this fn: for a lend it stands for the callee's place.
        // Inside a lambda it is already one of the lambda's own locals, numbered there.
        let remapped = self.f.remapped(var);
        let ty = match (var, remapped) {
            (_, Some(r)) => self.f.ty(r).clone(),
            (VarRef::Local(l), None) if !self.body.in_main => self.f.ty(*l).clone(),
            (VarRef::Local(l), None) => match self.f.get(*l) {
                Some(t) => t.clone(),
                None => {
                    let what = "a region's local the top level never bound".to_string();
                    Ty::Error(self.refuse(Unbuilt::Bug(what), span))
                }
            },
            (VarRef::Global(g), None) => self.globals[*g].clone(),
            (VarRef::Named(_), None) => {
                let what = "a const bound in a body".to_string();
                Ty::Error(self.refuse(Unbuilt::Bug(what), span))
            }
        };
        match (var, remapped) {
            (_, Some(r)) => r,
            (VarRef::Local(l), None) if !self.body.in_main => *l,
            (VarRef::Local(_) | VarRef::Global(_) | VarRef::Named(_), None) => {
                let l = self.temp(ty.clone());
                self.f.map(*var, l);
                l
            }
        }
    }
}

/// A region statement's parts, as the typed tree holds them.
pub(super) struct Region<'a> {
    pub callee: &'a Callee,
    pub recv: Option<&'a TArg>,
    pub args: &'a [TArg],
    pub var: &'a VarRef,
    pub lend: bool,
    pub bound: bool,
    pub body: &'a TExpr,
}

impl Lw<'_> {
    pub(super) fn region(&mut self, r: Region, out: &mut Vec<Stmt<Ty>>) {
        let Region {
            callee,
            recv,
            args,
            var,
            lend,
            bound,
            body,
        } = r;
        // A `for` is at the line of what it runs over.
        let first = recv.or(args.first());
        let site = match first {
            Some(TArg::Value(e) | TArg::Mut(e)) => self.site(e.span),
            None => self.site(body.span),
        };
        let a = self.args(recv, args, out);
        let l = self.region_local(var, body.span);
        let body_site = self.site(body.span);
        let mut b = Vec::new();
        let v = self.expr(body, &mut b);
        self.effect(v, &mut b);
        let target = match (callee, recv) {
            (Callee::Fn(f), _) => Target::Fn(f.clone()),
            (Callee::Value(c), _) => {
                let v = self.expr(c, out);
                Target::Value(Box::new(v))
            }
            (Callee::Trait(tr, method), r) => Target::Trait {
                tr: tr.tr,
                args: tr.args.clone(),
                method: *method,
                // The checker makes a trait's region only of a call with a receiver.
                self_ty: match r {
                    Some(r) => Self::self_ty(r),
                    None => {
                        let what = "a trait's region with no receiver".to_string();
                        Ty::Error(self.refuse(Unbuilt::Bug(what), body.span))
                    }
                },
                targs: Vec::new(),
                sets: Vec::new(),
                ret: Ty::Unit,
                ctx: 0,
            },
        };
        out.push(Stmt::Region {
            target,
            args: a,
            var: l,
            lend,
            bound,
            body: b,
            site,
            body_site,
        });
    }
}
