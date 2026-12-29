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
    /// Unifies `have` with `want`; on failure, what the comparison met.
    pub(super) fn unify_or_clash(&mut self, have: &Ty, want: &Ty) -> Result<(), Clash> {
        if self.unify(have, want) {
            return Ok(());
        }
        Err(self.clash(have, want))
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
