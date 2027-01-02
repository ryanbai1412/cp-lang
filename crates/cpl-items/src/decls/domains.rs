//! Which type parameters are domain parameters, and the fresh domains a result names.
use super::forms::Form;
use super::*;
use crate::views::Items;

/// A result's `domain C` slot holds the fresh domain's positions, a `Range<C>` (R02.9.3); the
/// fns from the `from`-th on have their field-wise bounds' walks checked first.
pub(super) fn fresh_results(d: &mut Decls, from: usize) {
    super::bounds::check_walks(d, from);
    // `-> Rooted<V, _, _>`: a `_` in a domain's place is a domain of its own, as a `domain C` is.
    if let Some(domain) = d.roles.domain {
        for f in d.ret_holes.clone() {
            let mut ret = d.fns[f].ret.clone();
            let made = fill_holes(&*d, &d.fns[f], &mut ret, domain);
            let item = d.fns[f].item.clone();
            for (nth, shown) in made {
                d.fresh_dom_at(&item, nth, shown);
            }
            d.fns[f].ret = ret;
        }
    }
    let range = (d.sugar.range_literal).and_then(|r| match &d.fns[r].ret {
        Ty::Struct(r, ..) => Some(*r),
        _ => None,
    });
    let Some(range) = range else {
        return;
    };
    for (f, slots) in std::mem::take(&mut d.fresh_slots) {
        if let Ty::Struct(_, args, _) = &mut d.fns[f].ret {
            for k in slots {
                if let Some(a) = args.get_mut(k) {
                    *a = Ty::Struct(range, vec![a.clone()], Vec::new());
                }
            }
        }
    }
}

/// Follow only the slots a signature passes its parameter to. A field
/// can lead back to the same struct through another parameter, so the
/// node in this search is a (struct, parameter) pair.
fn keys(d: &dyn Items, t: &Ty, domain: TraitId, i: usize) -> bool {
    let mut slots = Vec::new();
    key_slots(d, t, domain, i, &mut slots);
    reaches_domain(d, domain, slots)
}

fn key_slots(d: &dyn Items, t: &Ty, domain: TraitId, i: usize, slots: &mut Vec<(StructId, usize)>) {
    if let Ty::Struct(s, args, _) = t {
        for (k, a) in args.iter().enumerate() {
            if domain_at(d, a, domain, i) {
                slots.push((*s, k));
            }
        }
    }
    t.each_part(&mut |part| {
        if let cpl_ty::walk::Part::Ty(inner) = part {
            key_slots(d, inner, domain, i, slots);
        }
    });
}

fn reaches_domain(d: &dyn Items, domain: TraitId, mut slots: Vec<(StructId, usize)>) -> bool {
    let mut seen = HashSet::new();
    while let Some((s, k)) = slots.pop() {
        if !seen.insert((s, k)) {
            continue;
        }
        let decl = d.s(s);
        if decl
            .bounds
            .iter()
            .any(|(i, b)| *i == k && is_domain(d, b.tr, domain))
        {
            return true;
        }
        for (_, field) in &decl.fields {
            key_slots(d, field, domain, k, &mut slots);
        }
    }
    false
}

/// The argument itself, or a factor required by its domain impl
/// (e.g. both V and E in [(V, E)]Int). Recursion descends written
/// arguments only, never the layout of an instantiated type.
fn domain_at(d: &dyn Items, t: &Ty, domain: TraitId, i: usize) -> bool {
    let Ty::Struct(s, ts, _) = t else {
        return *t == Ty::Param(i);
    };
    d.impls_by_trait(domain).iter().any(|&m| {
        let m = d.imp(m);
        let Ty::Struct(f, ps, _) = &m.for_ else {
            return false;
        };
        f == s && ps.iter().zip(ts).any(|(p, a)| {
            matches!(p, Ty::Param(j) if m.bounds.iter().any(|(b, r)| b == j && is_domain(d, r.tr, domain)))
                && domain_at(d, a, domain, i)
        })
    })
}

/// Only trait identities matter here. A cycle can keep changing the
/// arguments of a supertrait without introducing a new trait.
fn is_domain(d: &dyn Items, t: TraitId, domain: TraitId) -> bool {
    if t == domain {
        return true;
    }
    let mut seen = HashSet::new();
    let mut pending = vec![t];
    while let Some(tr) = pending.pop() {
        if tr == domain {
            return true;
        }
        if seen.insert(tr) {
            pending.extend(d.t(tr).supers.iter().map(|r| r.tr));
        }
    }
    false
}

/// `f`'s result `t` with each `_` in a struct's domain place made a fresh domain of `f`'s item:
/// the `_` met `n`-th in pre-order takes slot `f.holes_from + n`, whether or not its place is a
/// domain's. Reads only struct and trait rows and `Domain` impls; gives each made domain's slot
/// and how it is shown.
pub(crate) fn fill_holes(
    d: &dyn Items,
    f: &FnDecl,
    t: &mut Ty,
    domain: TraitId,
) -> Vec<(u32, String)> {
    let mut made = Vec::new();
    fill(d, f, t, domain, &mut f.holes_from.clone(), &mut made);
    made
}

fn fill(
    d: &dyn Items,
    f: &FnDecl,
    t: &mut Ty,
    domain: TraitId,
    next: &mut u32,
    made: &mut Vec<(u32, String)>,
) {
    let Ty::Struct(s, ts, _) = t else {
        return;
    };
    for (k, a) in ts.iter_mut().enumerate() {
        if *a != Ty::Hole {
            fill(d, f, a, domain, next, made);
            continue;
        }
        let nth = *next;
        *next += 1;
        if reaches_domain(d, domain, vec![(*s, k)]) {
            made.push((nth, format!("{}.{}", f.name, d.s(*s).generics[k])));
            *a = Ty::Dom(cpl_ty::ty::DomId {
                item: f.item.clone(),
                body: None,
                nth,
            });
        }
    }
}

/// How many slots a result's `_`s take: one per `_` `fill_holes` meets.
pub(super) fn hole_slots(t: &Ty) -> u32 {
    let Ty::Struct(_, ts, _) = t else {
        return 0;
    };
    (ts.iter())
        .map(|a| if *a == Ty::Hole { 1 } else { hole_slots(a) })
        .sum()
}

/// Infer each function independently. Its owner contributes written
/// bounds and stored key positions, including keys hidden by a constructor.
/// Only the latter need an extra caller obligation.
pub(super) fn domain_params(d: &mut Decls, from: usize) {
    let Some(domain) = d.roles.domain else {
        return;
    };
    for row in from..d.fns.len() {
        let k = d.fns.id_at(row);
        let f = &d.fns[k];
        let mut inferred = Vec::new();
        let mut required = Vec::new();
        for i in 0..f.generics.len() {
            let bounded = f
                .bounds
                .iter()
                .chain(&f.implied)
                .any(|(j, b)| *j == i && is_domain(d, b.tr, domain));
            let stored = matches!(f.owner, Some(Owner::Struct(s))
                if d.structs[s].fields.iter().any(|(_, t)| keys(d, t, domain, i)));
            if stored && !bounded {
                required.push((
                    i,
                    TraitRef {
                        tr: domain,
                        args: Vec::new(),
                    },
                ));
            }
            if bounded
                || stored
                || matches!(f.owner, Some(Owner::Impl(m)) if d.impls[m].for_ == Ty::AnyRange(i))
                || f.params
                    .iter()
                    .map(|p| &p.ty)
                    .chain([&f.ret])
                    .chain(&f.self_ty)
                    .any(|t| keys(d, t, domain, i))
            {
                inferred.push(i);
            }
        }
        d.fns[k].implied.extend(required);
        if !inferred.is_empty() {
            d.domain_params.insert(k, inferred);
        }
    }
}

/// The program's top-level domains, which its declarations may name before each statement runs.
pub(super) fn top_domains(d: &mut Decls, read: &[(ItemId, Form)]) {
    for (id, f) in read {
        let Form::Domain(dd) = f else {
            continue;
        };
        let Some(name) = dd.name() else {
            continue;
        };
        let name = name.text().to_string();
        let t = dd
            .size()
            .and_then(|def| super::collect::product(d, id, &name, &def));
        let k = d.syms.intern(&name);
        if !d.top_doms.contains_key(&k) {
            if let Some(t) = &t {
                d.top_types.push((k, id.clone(), t.clone()));
            }
            let t = t.unwrap_or_else(|| d.new_dom(id));
            d.top_doms.insert(k, t);
        }
    }
    made_types(d, read);
}

/// `type Z = Mod(p)` names a type its declarations may name too: the struct at a fresh
/// singleton domain per value, which the statement fills when it runs (R03.5.1).
fn made_types(d: &mut Decls, read: &[(ItemId, Form)]) {
    for (id, f) in read {
        let Form::Alias(a) = f else {
            continue;
        };
        let cpl_syntax::ast::Type::Path(p) = &a.ty else {
            continue;
        };
        if !super::tyconv::takes_values(&a.ty) || d.top_doms.contains_key(&a.name) {
            continue;
        }
        let Some(last) = p.segments().last() else {
            continue;
        };
        let found = (d.syms.get(last.text())).and_then(|s| d.views[d.program.0].get(&s).copied());
        let Some(Named::Struct(s)) = found else {
            continue;
        };
        let count = p.args().map_or(0, |l| l.args().count());
        if count != d.structs[s].generics.len() {
            continue;
        }
        let given = (0..count).map(|_| d.new_dom(id)).collect();
        let t = Ty::Struct(s, given, Vec::new());
        d.top_types.push((a.name, id.clone(), t.clone()));
        d.top_doms.insert(a.name, t);
    }
}

impl super::Decls {
    /// The next fresh domain `item` declares, shown as `shown` (R02.9.3), kept among `top_doms`
    /// under a name its id makes, so another item's fresh domain renames none (items.md I4c).
    pub(crate) fn fresh_dom(&mut self, item: &ItemId, shown: String) -> Ty {
        let nth = self.reserve_doms(item, 1);
        self.fresh_dom_at(item, nth, shown)
    }

    /// `item`'s fresh domain in slot `nth`, shown as `shown`.
    pub(crate) fn fresh_dom_at(&mut self, item: &ItemId, nth: u32, shown: String) -> Ty {
        let t = self.dom_at(item, nth);
        if let Ty::Dom(i) = &t {
            let no = cpl_base::ids::ItemNo::of_key(0, &i.item);
            let k = self.syms.intern(&format!("${:x}.{}", no.0, i.nth));
            self.top_doms.insert(k, t.clone());
            self.fresh_doms.push((i.clone(), shown));
        }
        t
    }
}

impl super::Decls {
    /// The next domain `item` declares: the same id each time `item` is collected.
    pub(crate) fn new_dom(&mut self, item: &cpl_base::ids::ItemId) -> cpl_ty::ty::Ty {
        let nth = self.reserve_doms(item, 1);
        self.dom_at(item, nth)
    }

    /// The next `n` domain slots of `item`, by the first.
    pub(crate) fn reserve_doms(&mut self, item: &cpl_base::ids::ItemId, n: u32) -> u32 {
        let made = self.dom_made.entry(item.clone()).or_default();
        *made += n;
        *made - n
    }

    /// `item`'s domain in slot `nth`.
    fn dom_at(&mut self, item: &cpl_base::ids::ItemId, nth: u32) -> cpl_ty::ty::Ty {
        let key = cpl_ty::ty::DomId {
            item: item.clone(),
            body: None,
            nth,
        };
        if self.dom_seen.insert(key.clone()) {
            self.dom_keys.push(key.clone());
        }
        cpl_ty::ty::Ty::Dom(key)
    }
}
