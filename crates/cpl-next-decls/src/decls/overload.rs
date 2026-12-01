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
/// positional parameters: the first `n` take the positions, and each later one without a
/// default needs its label given (R06.1.6).
pub fn takes_call(f: &FnDecl, n: usize, given: &[&str]) -> bool {
    let mut ps = (f.params.iter())
        .take_while(|p| !p.variadic)
        .filter(|p| !p.named_only);
    let fits = ps.by_ref().take(n).count() == n || f.params.iter().any(|p| p.variadic);
    fits && ps.all(|p| p.default.is_some() || given.contains(&p.label.as_str()))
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

/// Whether methods `a` and `b` are a place pair: one reads its receiver, the other takes it
/// `mut` and lends a writable place, and every call fits both alike (R05.6.5).
fn place_pair(a: &FnDecl, b: &FnDecl) -> bool {
    let place = |f: &FnDecl| matches!(f.region, Some((true, _)));
    let (read, write) = if (a.self_mode, b.self_mode) == (SelfMode::Value, SelfMode::Mut) {
        (a, b)
    } else if (a.self_mode, b.self_mode) == (SelfMode::Mut, SelfMode::Value) {
        (b, a)
    } else {
        return false;
    };
    fn labels(f: &FnDecl) -> Vec<(&str, bool)> {
        let mut ls: Vec<_> = (f.params.iter())
            .map(|p| (p.label.as_str(), p.default.is_some()))
            .collect();
        ls.sort_unstable();
        ls
    }
    place(write)
        && read.region.is_none()
        && labels(read) == labels(write)
        && positional_range(read) == positional_range(write)
}

/// Whether `first` already has a form of a place pair.
fn clash_pair(d: &super::Decls, first: FnId) -> bool {
    d.place_pairs.contains_key(&first)
}

/// Adds `fid` to the overloads of `first`, a fn of its name declared before it in one scope,
/// when their required labels differ or their counts of positional arguments never meet, free
/// fns or methods alike: the first stands for the name (R06.1.6). Otherwise says why the two
/// can't both be, and `false`.
impl super::Decls {
    pub(super) fn join_overloads(
        &mut self,
        first: FnId,
        fid: FnId,
        item: &cpl_next_base::ids::ItemId,
        span: cpl_diag::Span,
    ) -> bool {
        let d = self;
        let free = d.f(first).self_ty.is_some() == d.f(fid).self_ty.is_some();
        let rest = d.overloads.get(&first).map_or(&[][..], Vec::as_slice);
        let clash = (std::iter::once(&first).chain(rest)).any(|o| {
            d.required_labels(*o) == d.required_labels(fid) && positional_overlap(d.f(*o), d.f(fid))
        });
        if free && !clash {
            d.overloads.entry(first).or_default().push(fid);
            return true;
        }
        if place_pair(d.f(first), d.f(fid)) && !clash_pair(d, first) {
            d.place_pairs.insert(first, fid);
            d.place_pairs.insert(fid, first);
            return true;
        }
        let name = d.f(fid).name.clone();
        // Two with a `self` and the same required labels are one method's overloads unless one
        // call could take both (R08.1.4); that test isn't built.
        if d.f(first).self_ty.is_some() && d.f(fid).self_ty.is_some() {
            d.errors
                .push(super::Unbuilt::MethodsOfOneName { name }.into());
            return false;
        }
        // One name and one set of required labels is one fn: nothing is chosen by argument type
        // (R02.11.3, R06.1.6).
        d.misdeclared.push((
            item.at(cpl_diag::Span::new(span.start, span.start)),
            cpl_diag::codes::OVERLOAD_BY_TYPE,
            format!("`{name}` is already a fn; one name is one fn"),
        ));
        false
    }
}
