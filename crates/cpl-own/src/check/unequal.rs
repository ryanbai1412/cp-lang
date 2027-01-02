//! What a branch's condition proves about two locals: unequal where it holds or where it fails.
use super::Var;
use cpl_ir::ir::{Arg, Expr, Passed, Place, EK};
use cpl_ty::ty::Ty;

/// The pair of locals a condition proves unequal where it holds (`i != j`) and where it fails
/// (`i == j`).
#[derive(Default)]
pub(crate) struct Unequal {
    pub holds: Option<(Var, Var)>,
    pub fails: Option<(Var, Var)>,
}

/// The pairs of locals condition `c` proves unequal where it holds and where it fails.
pub(crate) fn unequal(c: &Expr<Ty>) -> Unequal {
    let local = |a: &Arg<Ty>| {
        let Arg::Value(Passed(
            _,
            Expr {
                kind: EK::Copy(p) | EK::Pass(p, ..),
                ..
            },
        )) = a
        else {
            return None;
        };
        if let Place::Local(l) = p {
            Some(Var::Local(*l))
        } else if let Place::Global(g) = p {
            Some(Var::Global(*g))
        } else {
            None
        }
    };
    let EK::Intr(op, args, _) = &c.kind else {
        return Unequal::default();
    };
    let pair = if let [a, b] = &args[..] {
        local(a).zip(local(b))
    } else {
        None
    };
    match op.differs() {
        Some(true) => Unequal {
            holds: pair,
            fails: None,
        },
        Some(false) => Unequal {
            holds: None,
            fails: pair,
        },
        None => Unequal::default(),
    }
}
