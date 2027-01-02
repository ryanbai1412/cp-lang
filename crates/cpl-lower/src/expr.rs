//! The one match over the typed tree's expressions; each family lowers in its own module.
use super::*;

impl Lw<'_> {
    pub(super) fn expr(&mut self, e: &TExpr, out: &mut Vec<Stmt<Ty>>) -> Expr<Ty> {
        let value = self.initializer(e, out);
        if matches!(e.kind, TK::Call { .. } | TK::CallTrait { .. }) {
            self.spill(value, out)
        } else {
            value
        }
    }

    /// A local binding is already a sequencing point. Spilling a call here
    /// would bind a second local to a copy of its potentially lent result.
    pub(super) fn initializer(&mut self, e: &TExpr, out: &mut Vec<Stmt<Ty>>) -> Expr<Ty> {
        let ty = e.ty.clone();
        let site = self.site(e.span);
        let mk = |kind| Expr {
            kind,
            ty: ty.clone(),
            site,
        };
        match &e.kind {
            TK::Int(i) => mk(EK::Int(*i)),
            TK::Float(b) => mk(EK::F64(*b)),
            TK::Bool(b) => mk(EK::Bool(*b)),
            TK::Unit => mk(EK::Unit),
            TK::Error => untyped(e, site, out),
            TK::Text(t) => mk(EK::Text(t.clone())),
            TK::Unset => mk(EK::Intr(Intr::Unset, vec![], 0)),
            TK::Var(_)
            | TK::Field(..)
            | TK::Walked(..)
            | TK::Payload(..)
            | TK::Slot(..)
            | TK::Unwrapped(_) => mk(EK::Copy(self.place(e, out))),
            TK::WalkBuild(w, of, each) => mk(self.walk_build(*w, of, each, out)),
            TK::Variant(i, x) => mk(self.variant(*i, x, out)),
            TK::Tag(x) => mk(self.tag(x, out)),
            TK::Call { f, recv, args } => self.call(e, site, f, recv.as_deref(), args, out),
            TK::CallTrait {
                tr,
                method,
                recv,
                self_ty,
                targs,
                sets,
                args,
                ctx,
            } => {
                let to = TraitCall {
                    tr,
                    method: *method,
                    self_ty,
                    targs,
                    sets,
                    ctx: *ctx,
                };
                self.call_trait(e, site, to, recv.as_deref(), args, out)
            }
            TK::CallValue { callee, args } => self.call_value(e, site, callee, args, out),
            TK::Struct(fs) => self.struct_lit(e, fs, out),
            TK::Pack(x) => self.pack(x, out),
            TK::Positional(x) => self.positional(e, x, out),
            TK::FnItem(f) => self.fn_item(e, site, f),
            TK::Itself(id) => self.itself(e, site, id),
            TK::Lambda { id, params, body } => self.closure(*id, params, body, e),
            TK::Inject(x) => mk(EK::Inject(Box::new(self.expr(x, out)))),
            TK::Elem(x) => self.expr(x, out),
            TK::Owned(x) => self.owned(x, out),
            TK::Widen(x) => self.widen(e, site, x, out),
            TK::Bin(op, l, r) => self.bin(e, site, *op, l, r, out),
            TK::Cmp(op, l, r) => self.cmp(e, site, *op, l, r, out),
            TK::CharOf(x) => self.char_of(e, site, x, out),
            TK::CodeOf(x) => self.code_of(e, site, x, out),
            TK::ToU64(x) => self.u64_of(e, site, x, out),
            TK::ToI128(x) => self.i128_of(e, site, x, out),
            TK::Not(x) => self.not(e, site, x, out),
            TK::Neg(x) => self.neg(e, site, x, out),
            TK::If(c, a, b) => self.if_(e, site, c, a, b, out),
            TK::Block(ss, v) => self.block(e, site, ss, v.as_deref(), out),
            TK::DomLen(t) => mk(EK::DomLen(t.clone())),
            TK::TypeValue(t) => mk(EK::TypeValue(t.clone())),
            TK::DomCounted(t) => mk(EK::DomCounted(t.clone())),
            TK::HasBound(t, r) => mk(EK::HasBound(t.clone(), r.tr, r.args.clone())),
            TK::Ordinal(x) => self.ordinal(site, x, out),
            TK::DomOrd(x) => self.dom_ord(site, x, out),
            TK::DomFrom(t, x, kind) => self.dom_from(e, site, t, x, *kind, out),
            TK::CutOrd(t, x) => self.cut_ord(site, t, x, out),
            TK::DomHas(t, x) => self.dom_has(site, t, x, out),
            TK::DomNth(t, x) => self.dom_nth(e, site, t, x, out),
            TK::ReadInt => self.read_int(e, site, out),
        }
    }
}

/// A node's value at `site`, of the node's type.
pub(super) fn at(e: &TExpr, site: Site, kind: EK<Ty>) -> Expr<Ty> {
    Expr {
        kind,
        ty: e.ty.clone(),
        site,
    }
}

/// What the checker could not type traps where it runs (contract 4); the checker said why, and
/// a build that reaches it is not clean.
fn untyped(e: &TExpr, site: Site, out: &mut Vec<Stmt<Ty>>) -> Expr<Ty> {
    let mk = |kind| at(e, site, kind);
    out.push(Stmt::Check {
        kind: CheckKind::Untyped,
        cond: mk(EK::Bool(false)),
        msg: "a part with a type error ran".into(),
        site,
    });
    mk(EK::Intr(Intr::Unset, vec![], 0))
}
