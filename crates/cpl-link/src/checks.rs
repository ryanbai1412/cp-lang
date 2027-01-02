//! A checked operation's condition, linked: a check that a value is in a type parameter's domain
//! holds once the parameter is `Int`, which holds every integer.

use super::{Env, Linker};
use cpl_ir::ir::*;
use cpl_ir::prog::CTy;
use cpl_ty::intr::CheckKind;
use cpl_ty::ty::*;

impl Linker<'_> {
    pub(super) fn check(
        &mut self,
        kind: CheckKind,
        cond: &Expr<Ty>,
        msg: &str,
        site: Site,
        env: &Env,
    ) -> Stmt<CTy> {
        let domain = self.checked_domain(cond, env);
        let mut cond = self.expr(cond, env);
        // V(x) is unchecked for Int, a range store for an integer range,
        // and a position check for a declared domain (R03.1.4).
        if matches!(domain, Some(CTy::Int)) {
            cond.kind = EK::Bool(true);
        }
        let (kind, msg) = if kind == CheckKind::Domain
            && matches!(domain, Some(CTy::Range(..) | CTy::RangeTo(..)))
        {
            (CheckKind::RangeStore, "value outside the range")
        } else {
            (kind, msg)
        };
        Stmt::Check {
            kind,
            cond,
            msg: msg.to_string(),
            site,
        }
    }

    /// The domain whose length or lower bound the conversion checks.
    fn checked_domain(&mut self, e: &Expr<Ty>, env: &Env) -> Option<CTy> {
        if let EK::DomLen(t) | EK::DomLo(t) = &e.kind {
            return Some(self.targ(t, env));
        }
        let EK::Intr(_, args, _) = &e.kind else {
            return None;
        };
        args.iter().find_map(|a| {
            let Arg::Value(Passed(_, v)) = a else {
                return None;
            };
            self.checked_domain(v, env)
        })
    }
}
