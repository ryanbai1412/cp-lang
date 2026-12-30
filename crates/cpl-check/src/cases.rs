//! What one test case under `@!multitest` may leave for the next (R10.1.1).
use super::*;

/// An E0805: `name`, declared above `@!multitest`, holds a `dom` the case declares, first used
/// by the case at `span` in `item`.
pub(super) struct Leak {
    pub item: ItemId,
    pub span: Span,
    pub name: String,
    pub dom: String,
}

/// E0805: each name `above` (bound before `@!multitest`, with its type) whose type holds a
/// domain the case declares, one of `doms`, would carry that case's positions into the next
/// (R10.1.1). Each is said where the case `body` first uses it.
pub(super) fn per_test_leaks(
    above: &[(VarRef, String, Ty)],
    doms: &[(crate::DomId, String)],
    body: &[TStmt],
) -> Vec<Leak> {
    let mut out = Vec::new();
    for (v, name, ty) in above {
        let mut held = Vec::new();
        domain::doms_in(ty, &mut held);
        let Some((_, dom)) = doms.iter().find(|(d, _)| held.contains(d)) else {
            continue;
        };
        if let Some((item, span)) = first_use(body, *v) {
            let (name, dom) = (name.clone(), dom.clone());
            out.push(Leak {
                item,
                span,
                name,
                dom,
            });
        }
    }
    out
}

/// The item and span of the first read of `v` in `body`, in statements a walk or block holds too.
fn first_use(body: &[TStmt], v: VarRef) -> Option<(ItemId, Span)> {
    let mut item = None;
    for s in body {
        if let TStmt::Item(i) = s {
            item = Some(i.clone());
            continue;
        }
        let mut at = None;
        s.each(&mut |e| {
            if at.is_none() && matches!(e.kind, TK::Var(u) if u == v) {
                at = Some(e.span);
            }
        });
        if let Some(at) = at {
            return Some((item.clone()?, at));
        }
    }
    None
}
