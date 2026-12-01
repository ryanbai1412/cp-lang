//! What a branch's condition proves about two locals: unequal where it holds or where it fails.
use crate::shape::Stage;
use crate::Root;
use cpl_next_ir::ir::{Arg, Expr, Place, EK};

/// The pair of locals a condition proves unequal where it holds (`i != j`) and where it fails
/// (`i == j`).
#[derive(Default)]
pub(super) struct Unequal {
    pub holds: Option<(Root, Root)>,
    pub fails: Option<(Root, Root)>,
}

/// The pairs of locals condition `c` proves unequal where it holds and where it fails.
pub(super) fn unequal<T: Stage>(c: &Expr<T>) -> Unequal {
    let local = |a: &Arg<T>| {
        let Arg::Value(Expr {
            kind: EK::Copy(p) | EK::Pass(p, ..),
            ..
        }) = a
        else {
            return None;
        };
        if let Place::Local(l) = p {
            Some(Root::Local(*l))
        } else if let Place::Global(g) = p {
            Some(Root::Global(*g))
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
