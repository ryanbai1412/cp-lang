//! The domains a body declares for itself, which the index keys by their binders.
use super::*;

/// Each body's own domain, by its binder: its key and what hover shows of it.
pub(super) type BodyDomains = BTreeMap<ty::DomId, (DeclKey, Arc<Shown>)>;

/// Where each body declares its own domains (`domain N = ..` in a block), for the names of them
/// in every body, a nested fn's too.
pub(super) fn body_domains<'t>(
    (d, shows): (&Decls, &Shows),
    top: &Top,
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
            let item = owner.map_or_else(|| top.statement(&r.item), |f| fn_path(d, f));
            let binder = r.at.start;
            let key = DeclKey::Domain {
                item,
                name: name.clone(),
                binder,
            };
            let (title, docs) = shows.written(&r.item.at(r.at));
            let shown = Arc::new(Shown {
                title,
                ty: None,
                docs,
            });
            out.entry(dom.clone()).or_insert((key, shown));
        }
    }
    out
}
