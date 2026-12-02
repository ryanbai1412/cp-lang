//! Choosing among the fns of one name: by the labels a call gives and its count of
//! positional arguments (R06.1.6).
use super::{FnDecl, FnId, SelfMode};
use cpl_next_base::log::{Level, Log, Topic};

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
/// the call is the named-argument error (E0310). Each choice is traced to `log`.
pub fn overload(
    items: &dyn crate::views::Items,
    facts: &dyn crate::views::FnFacts,
    first: FnId,
    given: &[&str],
    (positional, by_name): (usize, bool),
    log: Log,
) -> Option<FnId> {
    let rest = facts.overloads(first);
    // One form is checked against the call's arguments where it is typed, not passed over.
    let counted = !rest.is_empty();
    let call = Call {
        given,
        positional,
        by_name,
        counted,
    };
    let forms = || std::iter::once(first).chain(rest.iter().copied());
    if log.wants(Topic::Decls, Level::Trace) {
        trace(log, items, &forms().collect::<Vec<_>>(), &call);
    }
    forms().find(|&f| misfit(items, f, &call).is_none())
}

/// A call as overload choice sees it: the labels it gives and its count of positional
/// arguments.
struct Call<'a> {
    given: &'a [&'a str],
    positional: usize,
    by_name: bool,
    /// Whether the count of positional arguments chooses too: there is more than one form.
    counted: bool,
}

/// Why fn `f` doesn't take `call`: a required label it leaves out, a label `f` lacks, or its
/// count of positional arguments. `None` when `f` takes it.
fn misfit(items: &dyn crate::views::Items, f: FnId, call: &Call) -> Option<&'static str> {
    let fd = items.f(f);
    let has = |l: &&str| fd.params.iter().any(|p| p.label == *l);
    // Called by name, a fn's `self` is its first positional argument (R08.1.4).
    let own = call.by_name && fd.self_ty.is_some() && fd.self_mode != SelfMode::None;
    let n = call.positional.checked_sub(usize::from(own));
    if !required_labels(items, f)
        .iter()
        .all(|l| call.given.contains(l))
    {
        Some("required")
    } else if !call.given.iter().all(has) {
        Some("label")
    } else if call.counted && !n.is_some_and(|n| takes_call(fd, n, call.given)) {
        Some("count")
    } else {
        None
    }
}

/// Overload choice as `log` events (signals.md 4.2): `decls=trace@NAME` shows each call of the
/// fns named NAME (`decls.overload`), and in its scope each form with why it was or was not
/// chosen: `chosen`, `later` (an earlier form took it), or its misfit.
fn trace(log: Log, items: &dyn crate::views::Items, forms: &[FnId], call: &Call) {
    let log = log.at(&items.f(forms[0]).name);
    if !log.on(Topic::Decls, Level::Trace) {
        return;
    }
    let (given, positional) = (call.given, call.positional);
    let why: Vec<Option<&str>> = forms.iter().map(|&f| misfit(items, f, call)).collect();
    let chosen = why.iter().position(Option::is_none);
    cpl_next_base::ev!(
        log,
        Decls,
        Trace,
        "overload",
        labels = given.join(" "),
        positional = positional,
        forms = forms.len(),
        found = chosen.is_some()
    );
    let _scope = log.open();
    for (k, (&f, why)) in forms.iter().zip(why).enumerate() {
        let why = why.unwrap_or(if Some(k) == chosen { "chosen" } else { "later" });
        let fd = items.f(f);
        let params: Vec<&str> = fd.params.iter().map(|p| p.label.as_str()).collect();
        cpl_next_base::ev!(
            log,
            Decls,
            Trace,
            "form",
            params = params.join(" "),
            why = why
        );
    }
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
