//! Per-function dependencies for inferred-result cycles and growing instantiations.
use super::*;

/// The call edges relevant to result inference and generic growth.
#[derive(Clone, PartialEq)]
pub struct Uses {
    pub holes: Vec<(cpl_base::ids::SourceId, FnId)>,
    /// The fn's name and where it is declared, as a cycle's error names it.
    pub name: String,
    pub span: cpl_base::ids::SourceId,
    pub grows: Vec<super::growing::Grows>,
}

impl Uses {
    /// Fn `f`'s body answer `a`; `ret_hole` says which fns have a `_` result.
    pub fn of(f: FnId, a: &BodyAnswer, items: &dyn Items, ret_hole: &dyn Fn(FnId) -> bool) -> Uses {
        let holes = if ret_hole(f) {
            a.typed
                .calls
                .iter()
                .filter(|(_, g)| ret_hole(*g))
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        Uses {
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
    let mut who = std::collections::BTreeMap::new();
    let (mut seen, mut todo) = (std::collections::BTreeSet::from([f]), vec![f]);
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
        (cpl_items::solve::result_sccs(&calls, span).into_iter()).find(|m| m.contains(&f))?;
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
