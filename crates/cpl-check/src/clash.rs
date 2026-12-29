//! What a failed comparison met, and the one rule that decides whether it is said
//! (check.md 4.3).
use super::*;
use cpl_ty::ty::Cause;

/// Why two types are not one: a real mismatch, or a comparison that reached an earlier error,
/// whose diagnostic already covers this one.
#[derive(Clone, Debug)]
pub(super) enum Clash {
    Shape,
    AtError(Cause),
}

impl Clash {
    /// Whether the comparison rules its pair out: a real mismatch, not an earlier error.
    pub(super) fn is_shape(&self) -> bool {
        matches!(self, Clash::Shape)
    }
}

impl Infer<'_> {
    /// A value flows into a slot of type `want`. The closed list of conversions lives here.
    /// How `a` and `b` could be one type, nothing solved: an unknown fits anything, and a part
    /// that is an earlier error is that error's, unless another part is a real mismatch.
    pub(super) fn fit(&self, a: &Ty, b: &Ty) -> Result<(), Clash> {
        match (self.shallow(a), self.shallow(b)) {
            (Ty::Error(c), _) | (_, Ty::Error(c)) => Err(Clash::AtError(c)),
            (Ty::Var(_), _) | (_, Ty::Var(_)) => Ok(()),
            (Ty::Struct(x, xs, _), Ty::Struct(y, ys, _)) if x == y && xs.len() == ys.len() => {
                let mut at = Ok(());
                for r in xs.iter().zip(&ys).map(|(p, q)| self.fit(p, q)) {
                    match r {
                        Err(Clash::Shape) => return r,
                        Err(c) if at.is_ok() => at = Err(c),
                        Ok(()) | Err(Clash::AtError(_)) => {}
                    }
                }
                at
            }
            (Ty::Raw(p), Ty::Raw(q)) | (Ty::Ref(p), Ty::Ref(q)) => self.fit(&p, &q),
            (Ty::Mut(p), Ty::Mut(q)) | (Ty::Lends(p), Ty::Lends(q)) => self.fit(&p, &q),
            (r, Ty::Int) | (Ty::Int, r) if r.is_int_range() => Ok(()),
            (p, q) => match p == q {
                true => Ok(()),
                false => Err(Clash::Shape),
            },
        }
    }
    /// What a failed comparison of `have` with `want` met: the first error either holds, or
    /// a real mismatch.
    pub(super) fn clash(&self, have: &Ty, want: &Ty) -> Clash {
        match self.error_cause(have).or_else(|| self.error_cause(want)) {
            Some(c) => Clash::AtError(c),
            None => Clash::Shape,
        }
    }
    /// What a verdict on `t` alone meets: the first error it holds, or `t` itself.
    pub(super) fn clash_in(&self, t: &Ty) -> Clash {
        self.error_cause(t).map_or(Clash::Shape, Clash::AtError)
    }
    /// Says `msg` at `span` for a real mismatch; one that reached an earlier error is that
    /// error's, and says nothing more. Either way, the cause of the type that fails here.
    #[track_caller]
    pub(super) fn report(&mut self, span: Span, msg: impl Into<Msg>, clash: Clash) -> Cause {
        match clash {
            Clash::AtError(c) => c,
            Clash::Shape => self.fail(span, msg),
        }
    }
    /// Unifies `have` with `want`, reporting `expected want, found have` at `span` when they
    /// are not one: the cause of the failure, if any.
    #[track_caller]
    pub(super) fn unify_said(&mut self, span: Span, have: &Ty, want: &Ty) -> Option<Cause> {
        let clash = self.unify_or_clash(have, want).err()?;
        let text = format!(
            "expected `{}`, found `{}`",
            self.show(want),
            self.show(have)
        );
        let msg = Msg::verdict(cpl_diag::codes::TYPE_MISMATCH, text);
        Some(self.report(span, msg, clash))
    }
}
