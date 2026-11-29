//! Choosing among the fns of one name: by the labels a call gives and its count of
//! positional arguments (R06.1.6).
use super::{FnDecl, FnId, SelfMode};

/// How many positional arguments a call of `f` may give: its positional parameters with no
/// default at least, all of them at most, any number past a `..xs` (R06.1.6).
pub fn positional_range(f: &FnDecl) -> (usize, Option<usize>) {
    let before = (f.params.iter())
        .take_while(|p| !p.variadic)
        .filter(|p| !p.named_only);
    let least = before.clone().filter(|p| p.default.is_none()).count();
    let most = (!f.params.iter().any(|p| p.variadic)).then(|| before.count());
    (least, most)
}

/// Whether a call giving `n` positional arguments fits `f`'s positional parameters.
pub fn takes_positional(f: &FnDecl, n: usize) -> bool {
    let (least, most) = positional_range(f);
    least <= n && most.is_none_or(|m| n <= m)
}

/// Whether a call giving `n` arguments by position and the labels `given` fits `f`'s
/// positional parameters: a label naming one fills it as a position would (R06.1.6).
pub fn takes_call(f: &FnDecl, n: usize, given: &[&str]) -> bool {
    let named = (f.params.iter())
        .take_while(|p| !p.variadic)
        .filter(|p| !p.named_only && given.contains(&p.label.as_str()))
        .count();
    takes_positional(f, n + named)
}

/// Whether one count of positional arguments fits both `a` and `b`.
pub fn positional_overlap(a: &FnDecl, b: &FnDecl) -> bool {
    let ((la, ma), (lb, mb)) = (positional_range(a), positional_range(b));
    ma.is_none_or(|m| lb <= m) && mb.is_none_or(|m| la <= m)
}

pub fn required_labels(items: &dyn crate::views::Items, d: FnId) -> Vec<&str> {
    let ps = &items.f(d).params;
    // A parameter after `..xs` is given only by its label, like one after `;`.
    let after = ps
        .iter()
        .position(|p| p.variadic)
        .map_or(ps.len(), |i| i + 1);
    let mut ls: Vec<&str> = (ps.iter().enumerate())
        .filter(|(i, p)| (p.named_only || *i >= after) && p.default.is_none())
        .map(|(_, p)| p.label.as_str())
        .collect();
    ls.sort_unstable();
    ls
}

/// The fn of `first`'s name a call giving the labels `given` takes: the one whose required
/// labels it gives and that has every label it gives (R06.1.6). None when no overload fits:
/// the call is the named-argument error (E0310).
pub fn overload(
    items: &dyn crate::views::Items,
    facts: &dyn crate::views::FnFacts,
    first: FnId,
    given: &[&str],
    (positional, by_name): (usize, bool),
) -> Option<FnId> {
    let rest = facts.overloads(first);
    // One form is checked against the call's arguments where it is typed, not passed over.
    let counted = !rest.is_empty();
    let fits = |f: FnId| {
        let has = |l: &&str| items.f(f).params.iter().any(|p| p.label == *l);
        // Called by name, a fn's `self` is its first positional argument (R08.1.4).
        let fd = items.f(f);
        let own = by_name && fd.self_ty.is_some() && fd.self_mode != SelfMode::None;
        let n = positional.checked_sub(usize::from(own));
        required_labels(items, f).iter().all(|l| given.contains(l))
            && given.iter().all(has)
            && (!counted || n.is_some_and(|n| takes_call(fd, n, given)))
    };
    (std::iter::once(first).chain(rest.iter().copied())).find(|f| fits(*f))
}
