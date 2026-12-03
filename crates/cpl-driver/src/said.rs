//! What the driver says of a body: its answer's errors, what is said of its fn beyond them,
//! lowering's and the as-written ownership rules', and an instance's at the call that chose it.

use super::*;

/// What an instance's answer says, said at the call that chose its type arguments: the user
/// can fix that call or the type, not the generic fn it reaches (R08.2.13).
pub(crate) fn at_call(
    items: &dyn cpl_items::views::Signatures,
    via: &inst::Via,
    msgs: &[diag::Msg],
) -> Vec<diag::Msg> {
    let Some(at) = &via.at else {
        return msgs.to_vec();
    };
    let names: Vec<&str> = (via.through.iter())
        .map(|g| items.f(*g).name.as_str())
        .collect();
    let label = format!("this call reaches `{}` at these types", names.join("` → `"));
    let inside = format!("in `{}`", names.last().copied().unwrap_or_default());
    let at_call = |mut m: diag::Msg| {
        if let Some(was) = m.at.replace(at.clone()) {
            m.labels.push((was, inside.clone()));
        }
        m.labels.insert(0, (at.clone(), label.clone()));
        m
    };
    msgs.iter().cloned().map(at_call).collect()
}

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
    let mut said: Vec<diag::Msg> = Vec::new();
    let lends = db.get::<linked::OwnCheck>(&(scope.clone(), build.clone(), true))?;
    for id in fns.into_iter().filter(|&id| answered_alone(items, id)) {
        let Some(a) = db.get::<linked::Body>(&(scope.clone(), build.clone(), true, id))? else {
            continue;
        };
        let low = db.get::<linked::Lowered>(&(scope.clone(), build.clone(), true, id))?;
        let more = (a.0.msgs.iter().cloned())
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
        Growth::Walk { names, at } => {
            let text = format!(
                "`{}` reaches itself at type arguments that hold its own: a walk of a type parameter's fields is checked at each type it is called at, and these grow without end",
                names.join("` → `"),
            );
            let mut m = Msg::verdict(code, text);
            m.help = Some(
                "walk a field's own fields in its type's impl, so each type is walked by its own"
                    .to_string(),
            );
            Msg::at(items.f(*at).span.clone(), m)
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
