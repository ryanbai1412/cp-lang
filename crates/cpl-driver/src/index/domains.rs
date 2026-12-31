//! The domains a body declares for itself, which the index keys by their binders.
use super::*;

/// Each body's own domain, by its binder: its key and what hover shows of it.
pub(super) type BodyDomains = BTreeMap<ty::DomId, (DeclKey, Arc<Shown>)>;

/// Where each body declares its own domains (`domain N = ..` in a block), for the names of them
/// in every body, a nested fn's too.
pub(super) fn body_domains<'t>(
    (d, shows): (&Decls, &Shows),
    (top, places): (&Top, &Places),
    bodies: impl Iterator<Item = (Option<ty::FnId>, &'t TypedFn)>,
) -> BodyDomains {
    let mut out = BTreeMap::new();
    for (owner, typed) in bodies {
        for r in &typed.resolved {
            let Resolution::BindsDomain { dom, name } = &r.to else {
                continue;
            };
            if top_domain(d, dom).is_some() {
                continue;
            }
            let Some(at) = places.local(&r.at) else {
                continue;
            };
            let item = owner.map_or_else(|| top.statement(&r.at.item), |f| fn_path(d, f));
            let key = DeclKey::Domain {
                item,
                name: name.clone(),
                binder: at.start,
            };
            let (title, docs) = shows.written(&r.at.item.at(at));
            let shown = Arc::new(Shown {
                title,
                ty: None,
                docs,
                members: Members::None,
            });
            out.entry(dom.clone()).or_insert((key, shown));
        }
    }
    out
}

/// Each type a body makes under a name (`type W = Mod(p)`, a product domain in a block), by the
/// type: its key and what hover shows of it.
pub(super) type BodyTypes = Vec<(Ty, DeclKey, Arc<Shown>)>;

/// Where each body makes its own named types, for the names of them in that body.
pub(super) fn body_types<'t>(
    (d, shows): (&Decls, &Shows),
    (top, places): (&Top, &Places),
    bodies: impl Iterator<Item = (Option<ty::FnId>, &'t TypedFn)>,
) -> BodyTypes {
    let mut out: BodyTypes = Vec::new();
    for (owner, typed) in bodies {
        for r in &typed.resolved {
            let Resolution::BindsType { ty, name } = &r.to else {
                continue;
            };
            if out.iter().any(|(t, ..)| t == ty) {
                continue;
            }
            let Some(at) = places.local(&r.at) else {
                continue;
            };
            let item = owner.map_or_else(|| top.statement(&r.at.item), |f| fn_path(d, f));
            let key = DeclKey::Local {
                item,
                name: name.clone(),
                binder: at.start,
            };
            let (title, docs) = shows.written(&r.at.item.at(at));
            let shown = Arc::new(Shown {
                title,
                ty: None,
                docs,
                members: Members::None,
            });
            out.push((ty.clone(), key, shown));
        }
    }
    out
}
