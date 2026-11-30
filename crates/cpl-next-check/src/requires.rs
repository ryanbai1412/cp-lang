//! R06.4.17: what a generic fn's callers decide of the `@reject`ed defaults it takes, its own
//! and those its generic calls leave open at its type parameters, answered per fn (structure.md
//! change 1b: no whole-program pass over every body). A fn's answer reads its callees'
//! answers; the fns of one call cycle settle as the least fixpoint of each other's.
use super::*;

/// What one fn's body says to this: its own open requirements and its generic calls.
#[derive(Clone, Default, PartialEq)]
pub struct Uses {
    pub requires: Vec<Requirement>,
    pub calls: Vec<(cpl_next_ir::ids::SourceId, FnId, Vec<Ty>)>,
}

impl Uses {
    pub fn of(tf: &TypedFn) -> Uses {
        Uses {
            requires: tf.requires.clone(),
            calls: (tf.calls.iter().filter(|c| !c.2.is_empty()).cloned()).collect(),
        }
    }
}

/// A fn's requirements, its callees' still open included, and the errors its calls decide.
#[derive(Clone, Default, PartialEq)]
pub struct Inherited {
    pub requires: Vec<Requirement>,
    pub decided: Vec<Msg>,
}

/// `uses`' answer, given each callee's requirements.
pub fn inherited(uses: &Uses, callee: &dyn Fn(FnId) -> Vec<Requirement>) -> Inherited {
    let mut out = Inherited {
        requires: uses.requires.clone(),
        decided: Vec::new(),
    };
    decide(&uses.calls, callee, &mut out, true);
    out
}

/// The errors the top level's `calls` decide: the top level has no parameter to leave one to.
pub fn decided_at_top(
    calls: &[(cpl_next_ir::ids::SourceId, FnId, Vec<Ty>)],
    callee: &dyn Fn(FnId) -> Vec<Requirement>,
) -> Vec<Msg> {
    let mut out = Inherited::default();
    decide(calls, callee, &mut out, false);
    out.decided
}

fn decide(
    calls: &[(cpl_next_ir::ids::SourceId, FnId, Vec<Ty>)],
    callee: &dyn Fn(FnId) -> Vec<Requirement>,
    out: &mut Inherited,
    open_is_ours: bool,
) {
    let mut said = HashSet::new();
    for (at, f, targs) in calls.iter().filter(|c| !c.2.is_empty()) {
        let sub = cpl_next_ir::ty::Subst {
            tys: targs,
            sets: &[],
        };
        for Requirement::Rejected {
            when,
            code,
            text,
            origin,
        } in callee(*f)
        {
            let when: Vec<(Ty, Ty)> = (when.iter())
                .map(|(t, is)| (sub.ty(t), is.clone()))
                .collect();
            match super::call::rejects(&when) {
                Some(true) if said.insert((at.clone(), origin.clone())) => {
                    out.decided.push(Msg {
                        labels: vec![(origin, "the default refused here".to_string())],
                        ..Msg::at(at.clone(), Msg::verdict(code, text))
                    });
                }
                Some(_) => {}
                None if open_is_ours => {
                    let r = Requirement::Rejected {
                        when,
                        code,
                        text,
                        origin,
                    };
                    if !out.requires.contains(&r) {
                        out.requires.push(r);
                    }
                }
                None => {}
            }
        }
    }
}
