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
        let int = self.reads_int_dom(cond, env);
        let cond = self.expr(cond, env);
        let cond = match int {
            true => Expr {
                kind: EK::Bool(true),
                ty: cond.ty,
                site: cond.site,
            },
            false => cond,
        };
        Stmt::Check {
            kind,
            cond,
            msg: msg.to_string(),
            site,
        }
    }

    /// Whether `e` reads the count or first position of a type parameter that is `Int` here, as
    /// the checks of a conversion `V(x)` do.
    fn reads_int_dom(&mut self, e: &Expr<Ty>, env: &Env) -> bool {
        if let EK::DomLen(t) | EK::DomLo(t) = &e.kind {
            return matches!(self.targ(t, env), CTy::Int);
        }
        let EK::Intr(_, args, _) = &e.kind else {
            return false;
        };
        for a in args {
            if let Arg::Value(v) = a {
                if self.reads_int_dom(v, env) {
                    return true;
                }
            }
        }
        false
    }
}
