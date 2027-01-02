//! Impl search as `log` events (plan/next/design/signals.md 4.2): `impls=trace@TRAIT` shows
//! each search (`impls.asked`), and in its scope each candidate impl with why it was or was not chosen.
use super::impls::{Applies, SearchPath};
use super::*;
use crate::paths::ItemPaths;
use cpl_base::ev;
use cpl_base::log::{Level, Topic};
use cpl_base::show::Names;
use cpl_ty::show::ty_text;

impl Impls<'_> {
    pub(super) fn trace_search(
        &self,
        t: &Ty,
        r: &TraitRef,
        path: &mut SearchPath,
        how: Applies,
        found: &[(ImplIdx, Vec<Ty>)],
    ) {
        if !self.log.wants(Topic::Impls, Level::Trace) {
            return;
        }
        let names = ItemPaths(self.items);
        let tr = (names.item(r.tr.0)).unwrap_or_else(|| self.items.t(r.tr).name.clone());
        let log = self.log.at(&tr);
        if !log.on(Topic::Impls, Level::Trace) {
            return;
        }
        let show = |t: &Ty| ty_text(t, &names);
        let args: Vec<String> = r.args.iter().map(show).collect();
        let n = found.len();
        ev!(
            log,
            Impls,
            Trace,
            "asked",
            ty = show(t),
            args = args.join(", "),
            found = n
        );
        let _scope = log.open();
        for (k, im) in self.trait_impls(r.tr) {
            let why = match self.args_in(im, t, &r.args, path) {
                _ if found.iter().any(|f| f.0 == k) => "chosen",
                None => "head",
                Some(b) if !self.applies(im, &b, path, how) => "bounds",
                Some(_) => "outranked",
            };
            ev!(
                log,
                Impls,
                Trace,
                "candidate",
                impl_for = show(&im.for_),
                why = why
            );
        }
    }
}
