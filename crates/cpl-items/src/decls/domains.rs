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

/// `t` keys by parameter `i`, also through a struct whose own parameter in that place is a
/// domain: `self: Dsu<V>`.
fn keys(d: &dyn Items, t: &Ty, domain: TraitId, i: usize, depth: usize) -> bool {
    let go = |t: &Ty| depth < 8 && keys(d, t, domain, i, depth + 1);
    match t {
        Ty::Struct(s, ts, _) => {
            ts.iter().any(go)
                || (ts.iter().enumerate()).any(|(k, a)| {
                    (d.s(*s)
                        .bounds
                        .iter()
                        .any(|(i, r)| *i == k && r.tr == domain)
                        && domain_at(d, a, domain, i, depth))
                        || (*a == Ty::Param(i)
                            && depth < 8
                            && (d.s(*s).fields.iter())
                                .any(|(_, f)| keys(d, f, domain, k, depth + 1)))
                })
        }
        Ty::Raw(e) | Ty::Ref(e) | Ty::Mut(e) | Ty::RangeTo(e, ..) => go(e),
        Ty::Fn(ps, r, _) => ps.iter().chain([&**r]).any(go),
        _ => false,
    }
}
/// `P` in a domain's place is one, and so is a part of it that `P`'s `Domain` impl bounds by
/// `Domain`: `V` in `[(V, V)]T` (R04.2.11).
fn domain_at(d: &dyn Items, t: &Ty, domain: TraitId, i: usize, depth: usize) -> bool {
    let Ty::Struct(s, ts, _) = t else {
        return *t == Ty::Param(i);
    };
    depth < 8
        && (d.impls_by_trait(domain).iter()).any(|&m| {
            let m = d.imp(m);
            let Ty::Struct(f, ps, _) = &m.for_ else {
                return false;
            };
            m.trait_.tr == domain && f == s && (ps.iter().zip(ts)).any(|(p, a)| {
                matches!(p, Ty::Param(j) if m.bounds.iter().any(|(b, r)| b == j && r.tr == domain))
                    && domain_at(d, a, domain, i, depth + 1)
            })
        })
}

/// `s`'s parameter `k` is a domain: a field keys by it, as `at: [Pre]V` does, or it is bounded so.
fn domain_param_of(d: &dyn Items, s: StructId, k: usize, domain: TraitId) -> bool {
    d.s(s)
        .bounds
        .iter()
        .any(|(i, r)| *i == k && is_domain(d, r.tr, domain, 0))
        || (d.s(s).fields.iter()).any(|(_, f)| keys(d, f, domain, k, 0))
}

/// Trait `t` is `Domain` or refines it, as `Ordered(Domain)` does.
fn is_domain(d: &dyn Items, t: TraitId, domain: TraitId, depth: usize) -> bool {
    t == domain
        || (depth < 8 && (d.t(t).supers.iter()).any(|r| is_domain(d, r.tr, domain, depth + 1)))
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
        if domain_param_of(d, *s, k, domain) {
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

/// A table in the owner's representation needs its key type to implement
/// Domain at every call, even when a constructor hides the table. In contrast,
/// a method name like `count` in a body can also come from another trait.
fn signature_domains(d: &mut Decls, k: FnId, domain: TraitId, used: &[usize]) {
    let f = &d.fns[k];
    let fields = match f.owner {
        Some(Owner::Struct(s)) => &d.structs[s].fields[..],
        _ => &[],
    };
    let mut added = Vec::new();
    let mut required = Vec::new();
    for i in 0..f.generics.len() {
        let stored = fields.iter().any(|(_, t)| keys(d, t, domain, i, 0));
        if stored
            && !f
                .bounds
                .iter()
                .chain(&f.implied)
                .any(|(j, b)| *j == i && is_domain(d, b.tr, domain, 0))
        {
            required.push((
                i,
                TraitRef {
                    tr: domain,
                    args: Vec::new(),
                },
            ));
        }
        if stored
            || used.contains(&i)
            || matches!(f.owner, Some(Owner::Impl(m)) if d.impls[m].for_ == Ty::AnyRange(i))
            || f.params
                .iter()
                .map(|p| &p.ty)
                .chain([&f.ret])
                .chain(&f.self_ty)
                .any(|t| keys(d, t, domain, i, 0))
        {
            added.push(i);
        }
    }
    d.fns[k].implied.extend(required);
    if !added.is_empty() {
        d.domain_params.insert(k, added);
    }
}

/// A type parameter in a place whose struct bounds it by `Domain`, in a fn's signature or in its
/// owner's fields, is a domain parameter (`struct Dsu<V>: parent: [V]V`, `Range<D>`): its body
/// may use what every domain has (R04.2). So is one passed where a trait bound's parameter is
/// one (`S: Indexed<D, T>`, whose `keys` is a `Range<D>`), and the `Self` of an `impl for _..=_`,
/// which only range types meet. An owner's stored keys also become caller obligations.
pub(super) fn domain_params(
    d: &mut Decls,
    from: usize,
    bodies: &HashMap<FnId, cpl_syntax::ast::FnBody>,
) {
    let Some(domain) = d.roles.domain else {
        return;
    };
    // A parameter whose body names one of `Domain`'s fns on it (`D.nth(k)`), or indexes a table
    // or an array by it (`[V] v => e`, `var s: [V]Int`), or walks it (`for v in V`), is one (R04.4.30).
    // One that names one of `Ordered`'s steps on it (`D.at(x)`) is ordered too (R04.2.31).
    use cpl_syntax::ast::{self as next, AstNode, GenericArg, Type};
    let dom_fns: Vec<Sym> = d.traits[domain].methods.keys().copied().collect();
    let steps: Vec<Sym> = (d.roles.order.iter())
        .flat_map(|tr| d.traits[tr].methods.keys().copied())
        .collect();
    let syms = &d.syms;
    let uses = |f: &FnDecl, body: Option<&next::FnBody>| -> (Vec<usize>, Vec<usize>) {
        let (mut found, mut ordered) = (Vec::new(), Vec::new());
        // Only a fn's own parameters are found, so a fn with none has no body to walk.
        let Some(body) = body.filter(|_| !f.generics.is_empty()) else {
            return (found, ordered);
        };
        let node = match body {
            next::FnBody::Block(b) => b.syntax().clone(),
            next::FnBody::Expr(e) => e.syntax().clone(),
        };
        let generic = |t: &cpl_syntax::tree::SyntaxToken| {
            let s = syms.get(t.text())?;
            f.generics.iter().position(|g| *g == s)
        };
        // `[V]`: a parameter that indexes a table or an array written in the body is a domain.
        let index = |dims: Option<next::Dims>, found: &mut Vec<usize>| {
            for a in dims.iter().flat_map(|d| d.args().collect::<Vec<_>>()) {
                let GenericArg::Type(Type::Path(p)) = a else {
                    continue;
                };
                if p.generic_args().is_some_and(|g| g.args().next().is_some()) {
                    continue;
                }
                let segs: Vec<_> = p.segments().collect();
                let [seg] = &segs[..] else {
                    continue;
                };
                if let Some(i) = generic(seg).filter(|i| !found.contains(i)) {
                    found.push(i);
                }
            }
        };
        for n in node.descendants() {
            if let Some(l) = next::LetStmt::cast(n.clone()) {
                if let Some(Type::Array(a)) = l.ty() {
                    index(a.dims(), &mut found);
                }
            } else if let Some(t) = next::TableExpr::cast(n.clone()) {
                index(t.syntax().children().find_map(next::Dims::cast), &mut found);
            } else if let Some(next::Expr::Name(w)) = (next::ForClause::cast(n.clone()))
                .and_then(|c| c.iter())
                .or_else(|| next::CompClause::cast(n.clone()).and_then(|c| c.iter()))
            {
                // `for v in V`: a parameter walked as a value is a domain.
                if let Some(i) = w
                    .ident()
                    .as_ref()
                    .and_then(generic)
                    .filter(|i| !found.contains(i))
                {
                    found.push(i);
                }
            } else if let Some(fe) = next::FieldExpr::cast(n) {
                let (Some(next::Expr::Name(b)), Some(m)) = (fe.base(), fe.name()) else {
                    continue;
                };
                let Some(i) = b.ident().as_ref().and_then(generic) else {
                    continue;
                };
                let m = syms.get(m.text());
                let step = m.is_some_and(|m| steps.contains(&m));
                if (step || m.is_some_and(|m| dom_fns.contains(&m))) && !found.contains(&i) {
                    found.push(i);
                }
                if step && !ordered.contains(&i) {
                    ordered.push(i);
                }
            }
        }
        (found, ordered)
    };
    let (used, ordered): (Vec<Vec<usize>>, Vec<Vec<usize>>) = (from..d.fns.len())
        .map(|r| d.fns.id_at(r))
        .map(|k| uses(&d.fns[k], bodies.get(&k)))
        .unzip();
    // A parameter written with bounds has the order they give it, and no more.
    for (k, mut os) in ordered.into_iter().enumerate() {
        os.retain(|i| {
            !d.fns[d.fns.id_at(from + k)]
                .bounds
                .iter()
                .any(|(p, _)| p == i)
        });
        if !os.is_empty() {
            d.ordered_params.insert(d.fns.id_at(from + k), os);
        }
    }
    for (r, used) in (from..).zip(&used) {
        signature_domains(d, d.fns.id_at(r), domain, used);
    }
    by_struct(d, from, &|k| bodies.get(&k), domain);
    // Through bounds, until no trait's or fn's domain parameters grow.
    loop {
        // A trait's parameter is a domain when one of its methods uses it as one, or when it is
        // passed to a supertrait's domain parameter. A supertrait's args are in `Self` and the
        // trait's own parameters: `IndexedMut<K, T>: Indexed<K, T>` passes `Param(1)` as `K`.
        fn trait_dom(d: &Decls, tr: TraitId, p: usize, depth: usize) -> bool {
            let t = &d.traits[tr];
            (t.methods.values())
                .any(|m| (d.domain_params.get(m)).is_some_and(|ds| ds.contains(&(p + 1))))
                || (depth < 8
                    && (t.supers.iter()).any(|sup| {
                        (sup.args.iter().enumerate()).any(|(q, a)| {
                            *a == Ty::Param(p + 1) && trait_dom(d, sup.tr, q, depth + 1)
                        })
                    }))
        }
        let mut grew = false;
        for r in 0..d.fns.len() {
            let k = d.fns.id_at(r);
            let more: Vec<usize> = (d.fns[k].bounds.iter())
                .flat_map(|(_, r)| {
                    (r.args.iter().enumerate()).filter_map(move |(p, a)| match a {
                        Ty::Param(j) => Some((r.tr, p, *j)),
                        _ => None,
                    })
                })
                .filter(|&(tr, p, _)| trait_dom(d, tr, p, 0))
                .map(|(_, _, j)| j)
                .collect();
            let ds = d.domain_params.entry(k).or_default();
            for j in more {
                if !ds.contains(&j) {
                    ds.push(j);
                    grew = true;
                }
            }
        }
        if !grew {
            break;
        }
    }
    d.domain_params.retain(|_, ds| !ds.is_empty());
}

/// Each struct a body names with one of `f`'s parameters among its type arguments (`Dsu<V>()`,
/// `var s: Dsu<V>`): the struct's name, the place `k` and the parameter `i`.
fn struct_places(
    d: &Decls,
    f: &FnDecl,
    body: Option<&cpl_syntax::ast::FnBody>,
) -> Vec<(String, usize, usize)> {
    use cpl_syntax::ast::{self as next, AstNode, GenericArg, Type};
    let mut out = Vec::new();
    let Some(body) = body.filter(|_| !f.generics.is_empty()) else {
        return out;
    };
    let node = match body {
        next::FnBody::Block(b) => b.syntax().clone(),
        next::FnBody::Expr(e) => e.syntax().clone(),
    };
    let lone = |p: &next::PathType| {
        let segs: Vec<_> = p.segments().collect();
        (segs.len() == 1).then(|| segs[0].text().to_string())
    };
    for n in node.descendants() {
        let (name, args) = if let Some(g) = next::GenericExpr::cast(n.clone()) {
            let Some(next::Expr::Name(b)) = g.base() else {
                continue;
            };
            let Some(t) = b.ident() else {
                continue;
            };
            (t.text().to_string(), g.args())
        } else if let Some(p) = next::PathType::cast(n) {
            let Some(name) = lone(&p) else {
                continue;
            };
            (name, p.generic_args())
        } else {
            continue;
        };
        for (k, a) in args
            .iter()
            .flat_map(|g| g.args().collect::<Vec<_>>())
            .enumerate()
        {
            let GenericArg::Type(Type::Path(p)) = a else {
                continue;
            };
            let i = (p.generic_args().is_none())
                .then(|| lone(&p))
                .flatten()
                .and_then(|n| d.syms.get(&n))
                .and_then(|s| f.generics.iter().position(|g| *g == s));
            if let Some(i) = i {
                out.push((name.clone(), k, i));
            }
        }
    }
    out
}

/// A parameter the body puts in a struct's domain place is one: `Dsu<V>()`, whose methods walk
/// `V`.
fn place_domains<'a>(
    d: &mut Decls,
    from: usize,
    body_of: &dyn Fn(FnId) -> Option<&'a cpl_syntax::ast::FnBody>,
    in_struct: &dyn Fn(StructId, usize) -> bool,
    domain: TraitId,
) {
    let placed: Vec<Vec<(String, usize, usize)>> = (from..d.fns.len())
        .map(|r| d.fns.id_at(r))
        .map(|k| struct_places(d, &d.fns[k], body_of(k)))
        .collect();
    for (r, uses) in (from..).zip(&placed) {
        let k = d.fns.id_at(r);
        let m = d.fns[k].module;
        let domain_place = |n: &str, j: usize| {
            d.struct_named(m, n)
                .is_some_and(|s| in_struct(s, j) || domain_param_of(d, s, j, domain))
        };
        let more: Vec<usize> = (uses.iter())
            .filter(|(n, j, _)| domain_place(n, *j))
            .map(|(_, _, i)| *i)
            .collect();
        if more.is_empty() {
            continue;
        }
        let ds = d.domain_params.entry(k).or_default();
        for i in more {
            if !ds.contains(&i) {
                ds.push(i);
            }
        }
    }
}

/// A struct's parameter that one of its methods treats as a domain is one in all of them, and in
/// every fn whose body puts a parameter in that place.
fn by_struct<'a>(
    d: &mut Decls,
    from: usize,
    body_of: &dyn Fn(FnId) -> Option<&'a cpl_syntax::ast::FnBody>,
    domain: TraitId,
) {
    let mut of_struct: HashMap<StructId, Vec<usize>> = HashMap::new();
    let mut by_fn: Vec<(&FnId, &Vec<usize>)> = d.domain_params.iter().collect();
    by_fn.sort_by_cached_key(|(f, _)| d.fns.row_of(**f));
    for (f, ds) in by_fn {
        if let Some(Owner::Struct(s)) = d.fns[f].owner {
            let n = d.structs[s].generics.len();
            let js = of_struct.entry(s).or_default();
            js.extend(
                ds.iter()
                    .filter(|&&j| j < n && !js.contains(&j))
                    .collect::<Vec<_>>(),
            );
        }
    }
    for r in from..d.fns.len() {
        let k = d.fns.id_at(r);
        let Some(Owner::Struct(s)) = d.fns[k].owner else {
            continue;
        };
        let Some(js) = of_struct.get(&s) else {
            continue;
        };
        let ds = d.domain_params.entry(k).or_default();
        for &j in js {
            if !ds.contains(&j) {
                ds.push(j);
            }
        }
    }
    let in_struct = |s, j| {
        of_struct
            .get(&s)
            .is_some_and(|js: &Vec<usize>| js.contains(&j))
    };
    place_domains(d, from, body_of, &in_struct, domain);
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
