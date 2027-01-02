//! A `-> lends` method that lends a `@cache` field of its receiver (R05.10.9): a later read
//! through the receiver may rewrite the field under the lend.
use super::{Keep, Srcs};
use cpl_diag::codes;
use cpl_ir::ir::{Arg, Expr, FuncKey, Passed, Place, Target, EK};
use cpl_ty::ty::Ty;

impl Keep<'_> {
    /// Walks returned `e` and says what it holds.
    pub(super) fn returned(&mut self, e: &Expr<Ty>) -> Srcs {
        self.expr(e);
        self.lends_cache(e);
        self.value(e)
    }
    fn lends_cache(&mut self, e: &Expr<Ty>) {
        if let Some(n) = self.cache_lent(e) {
            let m = format!(
                "this lends `@cache` field `{n}`, which a later read may change (R05.10.9)"
            );
            self.err_as(codes::BAD_PROJECTION, e.site, m);
        }
    }
    /// The `@cache` field of the receiver that returning `e` would lend.
    fn cache_lent(&self, e: &Expr<Ty>) -> Option<String> {
        let (FuncKey::Decl(g) | FuncKey::Ctx(g, _) | FuncKey::Lent(g, _)) = self.f.key else {
            return None;
        };
        let d = self.b.d;
        let s = (d.method_of(g)).filter(|_| d.declares_lends(g) && d.has_receiver(g))?;
        let me = self.f.params.first()?.0;
        let cached = |p: &Place<Ty>| {
            let i = field_of(p, me).filter(|&i| d.cached(s).get(i) == Some(&true))?;
            Some(d.text(d.fields(s)[i].0).to_string())
        };
        match &e.kind {
            EK::Copy(p) | EK::Lent(p) | EK::AddrOf(p) | EK::Pass(p, ..) => cached(p),
            EK::Inject(x) | EK::Widen(x) => self.cache_lent(x),
            EK::Call(t @ (Target::Fn(_) | Target::Trait { .. }), args, _) => {
                let f = self.decl(t).filter(|&f| d.declares_lends(f))?;
                let lends = d.lends(f);
                (args.iter().enumerate())
                    .filter(|(k, _)| lends.contains(k))
                    .find_map(|(_, a)| match a {
                        Arg::Value(Passed(_, v)) => self.cache_lent(v),
                        Arg::View(p) | Arg::Lend(p) => cached(p),
                    })
            }
            EK::MakeClosure(..)
            | EK::MakeStruct(..)
            | EK::WalkBuild { .. }
            | EK::MakeUnion(..)
            | EK::Move(..)
            | EK::Int(..)
            | EK::TypeValue(..)
            | EK::F64(..)
            | EK::Bool(..)
            | EK::Kept(..)
            | EK::Unit
            | EK::Text(..)
            | EK::DomLen(..)
            | EK::DomLo(..)
            | EK::DomHeld(..)
            | EK::DomCounted(..)
            | EK::HasBound(..)
            | EK::Tag(..)
            | EK::Intr(..)
            | EK::Call(..)
            | EK::CallValue(..) => None,
        }
    }
}

/// The field of local `me` that place `p` lies in.
fn field_of(p: &Place<Ty>, me: usize) -> Option<usize> {
    let is_me = |b: &Place<Ty>| match b {
        Place::Local(l) => *l == me,
        Place::Through(b) | Place::Deref(b) => matches!(**b, Place::Local(l) if l == me),
        Place::Global(_)
        | Place::Named(_)
        | Place::Field(..)
        | Place::Walked(..)
        | Place::Variant(..)
        | Place::Slot(..) => false,
    };
    match p {
        Place::Field(b, i) if is_me(b) => Some(*i),
        Place::Walked(_, b, _)
        | Place::Field(b, _)
        | Place::Variant(b, _)
        | Place::Deref(b)
        | Place::Slot(b, _) => field_of(b, me),
        Place::Through(b) => field_of(b, me),
        Place::Local(_) | Place::Global(_) | Place::Named(_) => None,
    }
}
