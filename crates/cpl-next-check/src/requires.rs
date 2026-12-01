//! R06.4.17: what a generic fn's callers decide of the `@reject`ed defaults it takes, its own
//! and those its generic calls leave open at its type parameters, answered per fn (structure.md
//! change 1b: no whole-program pass over every body). A fn's answer reads its callees'
//! answers; the fns of one call cycle settle as the least fixpoint of each other's.
use super::*;

/// What one fn's body says to this and to its `_` result's cycle: its own open requirements,
/// its generic calls and, for a `_`-result fn, its calls of other such fns.
#[derive(Clone, PartialEq)]
pub struct Uses {
    pub requires: Vec<Requirement>,
    pub calls: Vec<(cpl_next_base::ids::SourceId, FnId, Vec<Ty>)>,
    pub holes: Vec<(cpl_next_base::ids::SourceId, FnId)>,
    /// The fn's name and where it is declared, as a cycle's error names it.
    pub name: String,
    pub span: cpl_next_base::ids::SourceId,
    pub grows: Vec<super::growing::Grows>,
}

impl Uses {
    /// Fn `f`'s body answer `a`; `ret_hole` says which fns have a `_` result.
    pub fn of(f: FnId, a: &BodyAnswer, items: &dyn Items, ret_hole: &dyn Fn(FnId) -> bool) -> Uses {
        let tf = &a.typed;
        let holes = (tf.calls.iter())
            .filter(|c| ret_hole(f) && ret_hole(c.1))
            .map(|(at, g, _)| (at.clone(), *g))
            .collect();
        Uses {
            requires: tf.requires.clone(),
            calls: (tf.calls.iter().filter(|c| !c.2.is_empty()).cloned()).collect(),
            holes,
            name: items.f(f).name.clone(),
            span: items.f(f).span.clone(),
            grows: a.grows.clone(),
        }
    }
}

/// R02.9.7: the error of the cycle of `_`-result fns that `f` is in, said by the cycle's first
/// fn alone, so the cycle says it once whichever of its fns is asked first.
pub fn ret_cycle(f: FnId, uses: &dyn Fn(FnId) -> Option<std::sync::Arc<Uses>>) -> Option<Msg> {
    let mut calls = Vec::new();
    let mut who: HashMap<FnId, (cpl_next_base::ids::SourceId, String)> = HashMap::new();
    let (mut seen, mut todo) = (HashSet::from([f]), vec![f]);
    while let Some(g) = todo.pop() {
        let Some(u) = uses(g) else { continue };
        who.insert(g, (u.span.clone(), u.name.clone()));
        for (at, h) in &u.holes {
            calls.push((g, at.clone(), *h));
            if seen.insert(*h) {
                todo.push(*h);
            }
        }
    }
    let span = |g: FnId| who.get(&g).map(|w| w.0.clone());
    let members =
        (cpl_next_decls::solve::result_sccs(&calls, span).into_iter()).find(|m| m.contains(&f))?;
    if members.first() != Some(&f) {
        return None;
    }
    let inside = |g: &FnId| members.contains(g);
    let at = (calls.iter())
        .filter(|(g, _, h)| inside(g) && inside(h))
        .map(|c| c.1.clone())
        .min()?;
    let named = |m: &FnId| who.get(m).map(|w| w.1.clone()).unwrap_or_default();
    let name = |m: &FnId| format!("`{}`", named(m));
    let text = match &members[..] {
        [one] => cpl_diag::msgs::check::RET_HOLE_CALLS_ITSELF.say(&[&named(one)]),
        [rest @ .., last] => {
            let rest: Vec<String> = rest.iter().map(name).collect();
            let named = format!("{} and {}", rest.join(", "), name(last));
            cpl_diag::msgs::check::RET_HOLE_CALL_EACH_OTHER.say(&[&named])
        }
        [] => return None,
    };
    let mut msg = Msg::at(at, Msg::verdict(cpl_diag::codes::UNKNOWN_TYPE, text));
    msg.help = Some(cpl_diag::msgs::check::RET_HOLE_HELP.say(&[]));
    Some(msg)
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
    calls: &[(cpl_next_base::ids::SourceId, FnId, Vec<Ty>)],
    callee: &dyn Fn(FnId) -> Vec<Requirement>,
) -> Vec<Msg> {
    let mut out = Inherited::default();
    decide(calls, callee, &mut out, false);
    out.decided
}

fn decide(
    calls: &[(cpl_next_base::ids::SourceId, FnId, Vec<Ty>)],
    callee: &dyn Fn(FnId) -> Vec<Requirement>,
    out: &mut Inherited,
    open_is_ours: bool,
) {
    let mut said = HashSet::new();
    for (at, f, targs) in calls.iter().filter(|c| !c.2.is_empty()) {
        let sub = cpl_next_ty::ty::Subst {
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
