//! Choosing among the fns of one name: by the labels a call gives and its count of
//! positional arguments (R06.1.6).
use super::{FnDecl, FnId, SelfMode, Ty};
use cpl_base::log::{Level, Log, Topic};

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
/// parameters: every label must exist, the first `n` take the positions, and each later
/// positional without a default needs its label given (R06.1.6).
pub fn takes_call(f: &FnDecl, n: usize, given: &[&str]) -> bool {
    let mut ps = (f.params.iter())
        .take_while(|p| !p.variadic)
        .filter(|p| !p.named_only);
    let fits = ps.by_ref().take(n).count() == n || f.params.iter().any(|p| p.variadic);
    fits && accepts_labels(f, given)
        && ps.all(|p| p.default.is_some() || given.contains(&p.label.as_str()))
}

fn accepts_labels(f: &FnDecl, given: &[&str]) -> bool {
    // A trailing ..xs packs extra labels into a record (R06.1.5). Parameters
    // following a pack instead reserve labels for options, as in print.
    if f.params.last().is_some_and(|p| p.variadic) {
        return true;
    }
    given
        .iter()
        .all(|label| f.params.iter().any(|p| p.label == *label))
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
    choose_overload(
        items,
        facts,
        first,
        given,
        (positional, by_name),
        log,
        |forms| forms.first().copied(),
    )
}

/// Only ask for receiver types when labels and arity leave competing forms.
pub fn choose_overload(
    items: &dyn crate::views::Items,
    facts: &dyn crate::views::FnFacts,
    first: FnId,
    given: &[&str],
    (positional, by_name): (usize, bool),
    log: Log,
    choose: impl FnOnce(&[FnId]) -> Option<FnId>,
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
    // A free function sharing a receiver method's name is only a
    // candidate in free-call syntax (R11.3.3).
    let method = !by_name && items.f(first).self_mode != SelfMode::None;
    let mut fitting = forms().filter(|&f| {
        (!method || items.f(f).self_mode != SelfMode::None) && misfit(items, f, &call).is_none()
    });
    let chosen = match (fitting.next(), fitting.next()) {
        (Some(a), Some(b)) => {
            let mut candidates = vec![a, b];
            candidates.extend(fitting);
            choose(&candidates)
        }
        (one, _) => one,
    };
    if log.wants(Topic::Decls, Level::Trace) {
        trace(log, items, &forms().collect::<Vec<_>>(), &call, chosen);
    }
    chosen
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
    // Called by name, a fn's `self` is its first positional argument (R08.1.4).
    let own = call.by_name && fd.self_ty.is_some() && fd.self_mode != SelfMode::None;
    let n = call.positional.checked_sub(usize::from(own));
    if !required_labels(items, f)
        .iter()
        .all(|l| call.given.contains(l))
    {
        Some("required")
    } else if !accepts_labels(fd, call.given) {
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
fn trace(
    log: Log,
    items: &dyn crate::views::Items,
    forms: &[FnId],
    call: &Call,
    chosen: Option<FnId>,
) {
    let log = log.at(&items.f(forms[0]).name);
    if !log.on(Topic::Decls, Level::Trace) {
        return;
    }
    let (given, positional) = (call.given, call.positional);
    let why: Vec<Option<&str>> = forms.iter().map(|&f| misfit(items, f, call)).collect();
    cpl_base::ev!(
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
    for (&f, why) in forms.iter().zip(why) {
        let why = why.unwrap_or(if Some(f) == chosen { "chosen" } else { "later" });
        let fd = items.f(f);
        let params: Vec<&str> = fd.params.iter().map(|p| p.label.as_str()).collect();
        cpl_base::ev!(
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

/// R08.1.4 compares the declared receiver patterns in both directions.
/// A repeated parameter must bind to the same type throughout the pattern.
fn accepts_receiver(pattern: &FnDecl, other: &FnDecl) -> bool {
    let (Some(head), Some(ty)) = (&pattern.self_ty, &other.self_ty) else {
        return false;
    };
    super::impls::fit(None, head, ty, &mut vec![None; pattern.generics.len()])
}

pub fn more_specific_receiver(a: &FnDecl, b: &FnDecl) -> bool {
    accepts_receiver(b, a) && !accepts_receiver(a, b)
}

fn distinguished_by_receiver(a: &FnDecl, b: &FnDecl) -> bool {
    if a.getter || b.getter || a.self_mode == SelfMode::None || b.self_mode == SelfMode::None {
        return false;
    }
    matches!((&a.self_ty, &b.self_ty), (Some(Ty::Struct(x, ..)), Some(Ty::Struct(y, ..))) if x != y)
        || accepts_receiver(a, b) != accepts_receiver(b, a)
}

/// How fn `fid` meets `first`, a fn of its name declared before it in one scope, whose other
/// overloads are `rest` and which is `paired` already: the first stands for the name (R06.1.6).
pub(super) enum Join {
    /// Their required labels differ or their counts of positional arguments never meet.
    Overload,
    /// One reads its receiver and the other lends a writable place (R05.6.5).
    PlacePair,
    /// Two methods with one set of required labels.
    MethodsOfOneName,
    /// One name and one set of required labels: nothing is chosen by argument type.
    ByType,
}

/// Functions have no equality. A required callback slot and an equality-bound
/// value slot cannot take the same argument (R08.1.4).
fn disjoint_arguments(items: &super::Decls, a: &FnDecl, b: &FnDecl) -> bool {
    let ([x], [y]) = (a.params.as_slice(), b.params.as_slice()) else {
        return false;
    };
    if x.default.is_some() || y.default.is_some() || x.variadic || y.variadic {
        return false;
    }
    let excludes_function = |f: &FnDecl, ty: &Ty| {
        let Ty::Param(i) = ty else { return false };
        f.bounds
            .iter()
            .any(|(k, r)| k == i && items.operator_traits("==").any(|tr| tr == r.tr))
    };
    (matches!(x.ty, Ty::Fn(..)) && excludes_function(b, &y.ty))
        || (matches!(y.ty, Ty::Fn(..)) && excludes_function(a, &x.ty))
}

pub(super) fn join_as(
    items: &super::Decls,
    (first, rest, paired): (FnId, &[FnId], bool),
    fid: FnId,
) -> Join {
    let (f, g) = (items.f(first), items.f(fid));
    let free = f.self_ty.is_some() == g.self_ty.is_some();
    let clash = (std::iter::once(&first).chain(rest)).any(|o| {
        required_labels(items, *o) == required_labels(items, fid)
            && positional_overlap(items.f(*o), g)
            && !distinguished_by_receiver(items.f(*o), g)
            && !(f.self_ty.is_some()
                && g.self_ty.is_some()
                && disjoint_arguments(items, items.f(*o), g))
    });
    if place_pair(f, g) && !paired {
        Join::PlacePair
    } else if free && !clash {
        Join::Overload
    } else if f.self_ty.is_some() && g.self_ty.is_some() {
        Join::MethodsOfOneName
    } else {
        Join::ByType
    }
}

/// Joins `fid` to `first` as [`join_as`] says, or says why the two can't both be, and `false`.
impl super::Decls {
    pub(super) fn join_overloads(
        &mut self,
        first: FnId,
        fid: FnId,
        item: &cpl_base::ids::ItemId,
        span: cpl_diag::Span,
    ) -> bool {
        let d = self;
        let rest = d.overloads.get(&first).map_or(&[][..], Vec::as_slice);
        let paired = d.place_pairs.contains_key(&first);
        let name = d.f(fid).name.clone();
        match join_as(d, (first, rest, paired), fid) {
            Join::Overload => d.overloads.entry(first).or_default().push(fid),
            Join::PlacePair => {
                d.place_pairs.insert(first, fid);
                d.place_pairs.insert(fid, first);
            }
            // Telling two methods of one name and labels apart by the call isn't built (R08.1.4).
            Join::MethodsOfOneName => {
                d.errors
                    .push(super::Unbuilt::MethodsOfOneName { name }.into());
                return false;
            }
            Join::ByType => {
                d.misdeclared.push((
                    item.at(cpl_diag::Span::new(span.start, span.start)),
                    cpl_diag::codes::OVERLOAD_BY_TYPE,
                    format!("`{name}` is already a fn; one name is one fn"),
                ));
                return false;
            }
        }
        true
    }
}
