//! The domains a key names, taken from the bodies declaring them: a domain's rows are what
//! lets `impl_for` pick an impl for it (S11), so whatever is made from a key alone takes them.

use super::*;
use taken::group;

/// The types a key with `targs` and `sets` names: its type arguments and its sets' members.
pub(crate) fn key_tys(targs: &[CTy], sets: &[CSet]) -> Vec<CTy> {
    let members = sets.iter().flatten().map(|k| CTy::Clo(Box::new(k.clone())));
    targs.iter().cloned().chain(members).collect()
}

impl Linker<'_> {
    /// Takes every domain the types `tys` name, each from the body group declaring it.
    pub(crate) fn take_doms<'t>(&mut self, tys: impl IntoIterator<Item = &'t CTy>) {
        let mut doms = Vec::new();
        tys.into_iter().for_each(|t| doms_of(t, &mut doms));
        for d in doms {
            if self.cache.taken.domains.contains_key(&d) {
                continue;
            }
            let k = self.dom_body(&d);
            self.body(&k);
            if !self.cache.taken.domains.contains_key(&d) {
                let what = format!("link found no body declaring domain {d}");
                self.errors.push(Msg::internal(what));
            }
        }
    }
    /// The body group domain `d` is declared in: its fn copy's, or the top level's.
    fn dom_body(&self, d: &DomId) -> FuncKey {
        match &d.body {
            Some(DomBody {
                fn_at: FnAt::Fn(k),
                copy,
            }) => match self.v.decls.item_fn(&d.item, *k as usize) {
                Some(g) => group(BodyOf::Fn(g), *copy),
                None => FuncKey::Main,
            },
            Some(DomBody {
                fn_at: FnAt::Statements,
                ..
            })
            | None => FuncKey::Main,
        }
    }
}
