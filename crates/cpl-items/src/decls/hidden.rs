//! The type parameters a bound that leaves its trait's arguments out adds (R08.4.1).
use super::*;

pub(super) type Hidden = Vec<(HiddenOf, std::ops::Range<usize>)>;

/// The parameters each bound that leaves its trait's arguments out takes, at `generics`' end:
/// `heads` holds each bound's parameter, its place among that parameter's bounds, its trait and
/// how many arguments it writes.
pub(super) fn hidden_params(
    d: &mut Decls,
    heads: &[(Sym, usize, TraitId, usize)],
    generics: &mut Vec<Sym>,
) -> Hidden {
    let mut hidden = Vec::new();
    for &(param, j, tr, written) in heads {
        let n = d.traits[tr].defaults.len();
        let first_assoc = n - d.traits[tr].assoc.len();
        if written < n && (written >= first_assoc || d.traits[tr].defaults[written].is_none()) {
            let k = generics.len();
            let assoc = d.traits[tr].assoc.clone();
            for p in written..n {
                let name = match p.checked_sub(first_assoc) {
                    Some(a) => format!("{}.{}", d.syms.text(param), assoc[a]),
                    None => format!("{}.hidden", k + p - written),
                };
                generics.push(d.syms.intern(&name));
            }
            hidden.push((HiddenOf::Head(param, j), k..generics.len()));
            // An associated type's own bound leaves that trait's associated types out too.
            let bounds = d.traits[tr].assoc_bounds.clone();
            for (a, ab) in bounds {
                let p = a - 1;
                if p < written.max(first_assoc) {
                    continue;
                }
                let (bn, bassoc) = (
                    d.traits[ab.tr].defaults.len(),
                    d.traits[ab.tr].assoc.clone(),
                );
                if ab.args.len() >= bn {
                    continue;
                }
                let at = generics.len();
                let owner = d.syms.text(generics[k + p - written]).to_string();
                for q in ab.args.len()..bn {
                    let name = match q.checked_sub(bn - bassoc.len()) {
                        Some(b) => format!("{owner}.{}", bassoc[b]),
                        None => format!("{owner}.hidden{q}"),
                    };
                    generics.push(d.syms.intern(&name));
                }
                hidden.push((HiddenOf::Assoc(k + p - written, ab.tr), at..generics.len()));
            }
        }
    }
    // A supertrait written without its associated types leaves them out of every bound that
    // brings it, so `S: Bidir<T>` names `Seq`'s `S.Hit` (decision 724).
    for &(param, j, tr, _) in heads {
        for st in open_supers(d, heads, param, tr) {
            let owner = d.syms.text(param).to_string();
            let names: Vec<Sym> = (d.traits[st].assoc.clone().iter())
                .map(|a| d.syms.intern(&format!("{owner}.{a}")))
                .collect();
            if names.iter().any(|s| generics.contains(s)) {
                continue;
            }
            let k = generics.len();
            generics.extend(names);
            hidden.push((HiddenOf::Super(param, j, st), k..generics.len()));
        }
    }
    hidden
}

/// A trait's supertrait `r` with its defaults; one written without its associated types leaves
/// them to the impl, as an associated type's bound does (decision 724), unless the trait is an
/// alias, which is met by its supertraits whole.
pub(super) fn super_of_trait(d: &Decls, r: TraitRef, alias: bool) -> TraitRef {
    let st = &d.traits[r.tr];
    let n = r.args.len().max(st.defaults.len() - st.assoc.len());
    let mut r = d.with_defaults(r, &Ty::Param(0));
    if !alias {
        r.args.truncate(n);
    }
    r
}

/// The supertraits bound `r` of parameter `i`, the `key`th of its bounds, brings without their
/// associated types, with the hidden parameters standing for them.
pub(super) fn open_bounds(
    d: &Decls,
    hidden: &Hidden,
    key: (Sym, usize),
    r: &TraitRef,
    i: usize,
) -> Vec<TraitRef> {
    let mut out = Vec::new();
    for (h, ks) in hidden {
        if let HiddenOf::Super(p, j, st) = *h {
            if (p, j) == key {
                if let Some(mut s) = super_ref(d, r, i, st) {
                    s.args.extend(ks.clone().map(Ty::Param));
                    out.push(s);
                }
            }
        }
    }
    out
}

/// `tr`'s supertraits, transitively, in their own trait's parameters.
fn supers_of(d: &Decls, tr: TraitId) -> Vec<TraitRef> {
    let mut out = d.traits[tr].supers.clone();
    let mut k = 0;
    while k < out.len() {
        for s in &d.traits[out[k].tr].supers {
            if !(out.iter()).any(|o| o.tr == s.tr && o.args.len() == s.args.len()) {
                out.push(s.clone());
            }
        }
        k += 1;
    }
    out
}

/// The supertraits bound `tr` of `param` brings without their associated types that no bound
/// of `param` writes whole.
fn open_supers(
    d: &Decls,
    heads: &[(Sym, usize, TraitId, usize)],
    param: Sym,
    tr: TraitId,
) -> Vec<TraitId> {
    let mine: Vec<TraitId> = (heads.iter())
        .filter(|h| h.0 == param)
        .map(|h| h.2)
        .collect();
    let all: Vec<TraitRef> = mine.iter().flat_map(|&t| supers_of(d, t)).collect();
    let whole = |r: &TraitRef| r.args.len() >= d.traits[r.tr].defaults.len();
    let mut out = Vec::new();
    for s in supers_of(d, tr) {
        let written = mine.contains(&s.tr) || all.iter().any(|o| o.tr == s.tr && whole(o));
        if !whole(&s) && !written && !out.contains(&s.tr) {
            out.push(s.tr);
        }
    }
    out
}

/// The supertrait `st` bound `r` of parameter `i` brings, in `r`'s arguments.
fn super_ref(d: &Decls, r: &TraitRef, i: usize, st: TraitId) -> Option<TraitRef> {
    let mut todo = vec![r.clone()];
    while let Some(r) = todo.pop() {
        let tys: Vec<Ty> = std::iter::once(Ty::Param(i)).chain(r.args).collect();
        let sub = Subst {
            tys: &tys,
            sets: &[],
        };
        for s in &d.traits[r.tr].supers {
            let s = TraitRef {
                tr: s.tr,
                args: s.args.iter().map(|a| sub.ty(a)).collect(),
            };
            if s.tr == st && s.args.len() < d.traits[st].defaults.len() {
                return Some(s);
            }
            todo.push(d.with_defaults(s, &Ty::Param(i)));
        }
    }
    None
}
