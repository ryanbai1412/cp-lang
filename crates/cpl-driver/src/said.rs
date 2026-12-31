//! What the driver says of a body: its answer's errors, what is said of its fn beyond them,
//! lowering's and the as-written ownership rules'.

use super::*;

/// What is said of fn `g` beyond its body's own errors: its `_` result's call cycle and its
/// growing instantiations.
pub(crate) fn fn_said(
    keyed: &dyn check::Keyed,
    facts: &dyn cpl_items::views::FnFacts,
    g: ty::FnId,
) -> Vec<diag::Msg> {
    let cycle = facts.ret_hole(g).then(|| keyed.ret_cycle(g)).flatten();
    cycle.into_iter().chain(keyed.expansive(g)).collect()
}

/// The `@reject`ed defaults body `tf` of `g` decides for its callees. Only a generic call can.
pub(crate) fn decided(
    keyed: &dyn check::Keyed,
    g: ty::FnId,
    tf: &check::TypedFn,
) -> Vec<diag::Msg> {
    if !tf.calls.iter().any(|c| !c.2.is_empty()) {
        return Vec::new();
    }
    keyed
        .inherited(g)
        .map_or_else(Vec::new, |i| i.decided.clone())
}

/// Each of `fns` in `scope`, answered alone and said: its body's errors and what is said of it
/// beyond them, each once.
pub(crate) fn said_alone(
    db: &Db,
    (scope, build): (&linked::Scope, &Build),
    items: &dyn cpl_items::views::Items,
    facts: &dyn cpl_items::views::FnFacts,
    keyed: &dyn check::Keyed,
    fns: Vec<ty::FnId>,
) -> Result<Vec<diag::Msg>, DbError> {
    let judge = build.judge.clone();
    let build = &build.checking();
    let mut said: Vec<diag::Msg> = Vec::new();
    let lends = db.get::<linked::OwnCheck>(&(scope.clone(), build.clone(), true))?;
    for id in fns.into_iter().filter(|&id| answered_alone(items, id)) {
        let Some(a) = db.get::<linked::Body>(&(scope.clone(), build.typing(), true, id))? else {
            continue;
        };
        let low = db.get::<linked::Lowered>(&(scope.clone(), build.clone(), true, id))?;
        let more = (a.0.said(judge.as_ref()).into_iter())
            .chain(fn_said(keyed, facts, id))
            .chain(decided(keyed, id, &a.0.typed))
            .chain(low.map_or_else(Vec::new, |l| l.0.errors.clone()))
            .chain(lends.0.errors.get(&Some(id)).into_iter().flatten().cloned());
        for m in more {
            if !said.contains(&m) {
                said.push(m);
            }
        }
    }
    Ok(said)
}

/// What is said of instance growth link found: E0319 at the fn that grows.
pub(crate) fn growth_msg(
    items: &dyn cpl_items::views::Items,
    g: &cpl_ir::prog::Growth,
) -> cpl_base::msg::Msg {
    use cpl_base::msg::Msg;
    use cpl_ir::prog::Growth;
    let code = cpl_diag::codes::GROWING_INSTANTIATION;
    match g {
        Growth::Dispatch { name, at } => {
            let text = cpl_diag::msgs::ir::GROWING_INSTANTIATION_THROUGH_A_TRAIT.say(&[name]);
            let m = Msg::verdict(code, text);
            match at {
                Some(f) => Msg::at(items.f(*f).span.clone(), m),
                None => m,
            }
        }
    }
}

/// `es`, said by `stage`, but for what lies where the parser could not read.
pub(crate) fn staged(
    stage: Stage,
    es: &[diag::Msg],
    loaded: &modules::Loaded,
    rejected: &[SourceId],
) -> Vec<Diag> {
    let unread = |m: &&diag::Msg| {
        (m.at.as_ref()).is_some_and(|a| rejected.iter().any(|p| overlaps_in(p, a)))
    };
    let mut out: Vec<Diag> = Vec::new();
    for e in es.iter().filter(|m| stage == Stage::Syntax || !unread(m)) {
        // One cause read from several places (an alias at each use) is said once.
        let d = Diag::new(stage, e, loaded);
        if !out.contains(&d) {
            out.push(d);
        }
    }
    out
}

/// What reached bodies say, each checked error once.
#[derive(Default)]
pub(crate) struct Said {
    pub(crate) checked: Vec<diag::Msg>,
    pub(crate) lowered: Vec<diag::Msg>,
}
impl Said {
    pub(crate) fn take(&mut self, (checked, lowered): (Vec<diag::Msg>, Vec<diag::Msg>)) {
        for m in checked {
            if !self.checked.contains(&m) {
                self.checked.push(m);
            }
        }
        self.lowered.extend(lowered);
    }
}
