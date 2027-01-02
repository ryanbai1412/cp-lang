//! The views a check reads, each a `decl_read(scope, read)` query answered from `decls(scope)`
//! and cut off by value (items.md 7a, I3a): a check depends on what it read, not on all of
//! `decls`.

use super::tops::{TopAt, TopValueAt};
use crate::front::answers::{ImplsOf, MethodsOf, RolesOf, RowOwnersOf, SignatureOf};
use crate::linked::Scope;

use cpl_base::log::{Topic, Val};
use cpl_base::show::{Names, Show, Shown};
use cpl_db::db::{Computing, DbError, Query};
#[cfg(test)]
use cpl_items::decls::Decls;
use cpl_items::decls::{
    FnDecl, FnFacts, ModId, RowOwners, Signature, StructDecl, StructFacts, TraitDecl, TraitFacts,
};
use cpl_items::sym::Sym;
use cpl_items::views;

use cpl_ty::ty::{FnId, StructId, TraitId};
use std::any::Any;
use std::sync::Arc;

/// Each read names its arguments and a reference projection for differential tests.
macro_rules! reads {
    ($d:ident; $($v:ident($($a:ident: $t:ty),*) => $e:expr;)*) => {
        /// One view a check reads: its method and arguments.
        #[derive(Clone, PartialEq, Eq, Hash)]
        pub(crate) enum Read {
            $($v($($t),*),)*
        }

        impl Read {
            pub(crate) fn name(&self) -> &'static str {
                match self {
                    $(Read::$v(..) => stringify!($v),)*
                }
            }

            /// The view's answer, or [`Gone`] when an argument names nothing in `$d`: a
            /// check kept from an earlier `decls` asks again about the ids it read, and an
            /// edit may have removed one.
            #[cfg(test)]
            fn project(&self, $d: &cpl_items::decls::Decls) -> Got {
                use tests::Present;
                match self {
                    $(Read::$v($($a),*) => match true $(&& $a.present($d))* {
                        true => got($e),
                        false => got(Gone),
                    },)*
                }
            }
        }
    };
}

reads! { d;
    MethodsNamed(name: Sym) => views::Methods::methods_named(d, *name).to_vec();
    TraitsDeclaring(name: Sym) => views::Methods::traits_declaring(d, *name);
    RenamedFrom(name: String) => views::Methods::renamed_from(d, name);
    MethodNames() => views::Methods::method_names(d);
    ItemsRangesAfter(a0: cpl_base::ids::ItemId) => <Decls as views::Items>::ranges_after(d, a0).into_iter().cloned().collect::<Vec<_>>();
    ItemsF(a0: FnId) => <Decls as views::Items>::f(d, *a0).clone();
    ItemsS(a0: StructId) => <Decls as views::Items>::s(d, *a0).clone();
    ItemsT(a0: TraitId) => <Decls as views::Items>::t(d, *a0).clone();
    ItemsStructIds() => <Decls as views::Items>::struct_ids(d);
    ItemsContextKey(a0: cpl_items::decls::ContextId) => <Decls as views::Items>::context_key(d, *a0).clone();
    ItemsContext(a0: cpl_items::decls::ContextId) => <Decls as views::Items>::context(d, *a0).clone();
    ItemsTopName(a0: cpl_ty::ty::TopValueId) => <Decls as views::Items>::top_name(d, *a0);
    ItemsDomRows(a0: cpl_ty::ty::DomId) => <Decls as views::Items>::dom_rows(d, a0);
    ItemsFnsOf(a0: cpl_base::ids::ItemId) => <Decls as views::Items>::fns_of(d, a0).to_vec();
    ItemsFnPlace(a0: FnId) => <Decls as views::Items>::fn_place(d, *a0);
    ItemsStructPlace(a0: StructId) => <Decls as views::Items>::struct_place(d, *a0);
    ItemsTraitPlace(a0: TraitId) => <Decls as views::Items>::trait_place(d, *a0);
    ItemsContextPlace(a0: cpl_items::decls::ContextId) => <Decls as views::Items>::context_place(d, *a0);
    ItemErrorsFnErrors(a0: FnId) => <Decls as views::ItemErrors>::fn_errors(d, *a0).to_vec();
    ItemErrorsStructErrors(a0: StructId) => <Decls as views::ItemErrors>::struct_errors(d, *a0).to_vec();
    ItemErrorsTraitErrors(a0: TraitId) => <Decls as views::ItemErrors>::trait_errors(d, *a0).to_vec();
    ItemErrorsModuleErrors(a0: ModId) => <Decls as views::ItemErrors>::module_errors(d, *a0).to_vec();
    FnFactsWritesCache(a0: FnId) => <Decls as views::FnFacts>::writes_cache(d, *a0);
    FnFactsOverloads(a0: FnId) => <Decls as views::FnFacts>::overloads(d, *a0).to_vec();
    FnFactsDomainParams(a0: FnId) => <Decls as views::FnFacts>::domain_params(d, *a0).to_vec();
    FnFactsValueParams(a0: FnId) => <Decls as views::FnFacts>::value_params(d, *a0).to_vec();
    FnFactsMemoClear(a0: FnId) => <Decls as views::FnFacts>::memo_clear(d, *a0);
    FnFactsRetHole(a0: FnId) => <Decls as views::FnFacts>::ret_hole(d, *a0);
    FnFactsRefused(a0: FnId) => <Decls as views::FnFacts>::refused(d, *a0);
    FnFactsBodyRejected(a0: FnId) => <Decls as views::FnFacts>::body_rejected(d, *a0);
    FnFactsArgMayBeDomain(a0: TraitId, a1: usize) => <Decls as views::FnFacts>::arg_may_be_domain(d, *a0, *a1);
    FnFactsPlacePair(a0: FnId) => <Decls as views::FnFacts>::place_pair(d, *a0);
}

impl Show for Read {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.field("read", Val::Text(self.name().to_string()));
    }
}

/// A view's answer, compared by value whatever its type.
#[derive(Clone)]
pub(crate) struct Got(Arc<dyn Same>);

pub(crate) trait Same: Any + Send + Sync {
    fn same(&self, o: &dyn Same) -> bool;
    fn any(&self) -> &dyn Any;
}

impl<T: PartialEq + Send + Sync + 'static> Same for T {
    fn same(&self, o: &dyn Same) -> bool {
        o.any().downcast_ref::<T>() == Some(self)
    }
    fn any(&self) -> &dyn Any {
        self
    }
}

impl Got {
    /// A stale dependency can name a removed row. A different value
    /// type, however, is a bug in the view or the query projection.
    pub(super) fn live<T: 'static>(&self) -> Option<&T> {
        if self.0.any().is::<Gone>() {
            return None;
        }
        Some(self.get().expect("declaration answer has the wrong type"))
    }

    /// The answer, when it is a `T`.
    pub(crate) fn get<T: 'static>(&self) -> Option<&T> {
        self.0.any().downcast_ref()
    }
}

/// The answer to a read whose argument names nothing in `decls`.
#[derive(PartialEq)]
pub(super) struct Gone;

pub(super) fn got<T: PartialEq + Send + Sync + 'static>(t: T) -> Got {
    Got(Arc::new(t))
}

/// An optional lookup whose caller borrows the value directly when present.
pub(super) fn optional<T: PartialEq + Send + Sync + 'static>(value: Option<T>) -> Got {
    value.map_or_else(|| got(Gone), got)
}

impl PartialEq for Got {
    fn eq(&self, o: &Got) -> bool {
        self.0.same(&*o.0)
    }
}

impl Eq for Got {}

impl Show for Got {
    fn show(&self, _: &dyn Names, _: &mut Shown) {}
}

/// `decl_read(scope, read)`: `read`'s answer from `decls(scope)`.
pub(crate) struct DeclRead;
impl Query for DeclRead {
    type Key = (Scope, Read);
    type Value = Got;
    const NAME: &'static str = "decl_read";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, (scope, r): &Self::Key) -> Result<Self::Value, DbError> {
        let rows = SigRows { db, scope };
        let methods = || db.get::<MethodsOf>(scope).map(|index| index.0);
        Ok(match r {
            Read::MethodsNamed(name) => got(methods()?.methods_named(*name).to_vec()),
            Read::TraitsDeclaring(name) => got(methods()?.traits_with(*name)),
            Read::RenamedFrom(name) => got(methods()?.renamed_from(name)),
            Read::MethodNames() => {
                let tables = db.get::<super::DeclTablesOf>(scope)?.0;
                let mut names: Vec<_> = methods()?.methods.keys().copied().collect();
                names.sort_by_key(|name| tables.syms.text(*name));
                got(names)
            }
            Read::ItemsTopName(id) => {
                let value = db.get::<TopValueAt>(&(scope.clone(), TopAt(*id)))?;
                got(value.0.map(|v| v.name))
            }
            Read::ItemsRangesAfter(item) => {
                let d = crate::front::queries::declared(db, scope)?;
                got(views::Items::ranges_after(&*d, item)
                    .into_iter()
                    .cloned()
                    .collect::<Vec<_>>())
            }
            Read::ItemsDomRows(key) => {
                let d = crate::front::queries::declared(db, scope)?;
                got(views::Items::dom_rows(&*d, key))
            }
            Read::ItemsStructIds() => got(rows.owners()?.struct_ids.clone()),
            Read::ItemsFnPlace(id) => optional(rows.owners()?.fn_place(*id)),
            Read::ItemsStructPlace(id) => optional(rows.owners()?.struct_place(*id)),
            Read::ItemsTraitPlace(id) => optional(rows.owners()?.trait_place(*id)),
            Read::ItemsContextKey(id) => {
                optional(rows.owners()?.context_row(*id).map(|(k, _)| k.clone()))
            }
            Read::ItemsContextPlace(id) => {
                optional(rows.owners()?.context_row(*id).map(|(_, p)| *p))
            }
            Read::ItemsContext(id) => {
                let owners = rows.owners()?;
                let sig = rows.sig(owners.context_row(*id).map(|(key, _)| &key.item))?;
                let context = sig
                    .as_ref()
                    .and_then(|s| s.contexts.iter().find(|(i, _)| i == id));
                optional(context.map(|(_, context)| context.clone()))
            }
            Read::ItemsF(f) => rows.of_fn(*f, &|d, _| got(d.clone()))?,
            Read::ItemsS(s) => rows.of_struct(*s, &|d, _| got(d.clone()))?,
            Read::ItemsT(t) => rows.of_trait(*t, &|d, _| got(d.clone()))?,
            Read::ItemsFnsOf(item) => {
                let sig = rows.sig(Some(item))?;
                let mut fns: Vec<_> = sig.iter().flat_map(|s| &s.fns).collect();
                fns.sort_by_key(|(_, d, _)| d.at);
                got(fns.iter().map(|(f, ..)| *f).collect::<Vec<FnId>>())
            }
            Read::ItemErrorsModuleErrors(m) => {
                let a = crate::front::answers::ModuleAnswerOf::at(db, scope, *m)?;
                optional(a.0.as_ref().as_ref().map(|a| a.errors.clone()))
            }
            Read::ItemErrorsTraitErrors(t) => rows.of_trait(*t, &|_, x| got(x.errors.clone()))?,
            Read::ItemErrorsStructErrors(s) => rows.of_struct(*s, &|_, x| got(x.errors.clone()))?,
            Read::FnFactsArgMayBeDomain(tr, j) => rows.arg_may_be_domain(*tr, *j)?,
            Read::FnFactsWritesCache(f) => rows.writes_cache(*f)?,
            Read::FnFactsValueParams(f) => rows.of_fn(*f, &|d, _| got(d.value_params.clone()))?,
            Read::FnFactsDomainParams(f) => {
                rows.of_fn(*f, &|_, x| got(x.domain_params.clone().unwrap_or_default()))?
            }
            Read::FnFactsMemoClear(f) => rows.of_fn(*f, &|_, x| got(x.memo_clear))?,
            Read::FnFactsRetHole(f) => rows.of_fn(*f, &|_, x| got(x.ret_hole))?,
            Read::FnFactsRefused(f) => rows.of_fn(*f, &|_, x| got(x.refused))?,
            Read::FnFactsBodyRejected(f) => rows.of_fn(*f, &|_, x| got(x.rejected_body))?,
            Read::ItemErrorsFnErrors(f) => rows.of_fn(*f, &|_, x| got(x.errors.clone()))?,
            Read::FnFactsOverloads(f) => rows.of_fn(*f, &|_, x| got(x.overloads.clone()))?,
            Read::FnFactsPlacePair(f) => rows.of_fn(*f, &|_, x| got(x.place_pair))?,
        })
    }
}

/// A scope's rows, each read from the signature of the item that declares it.
struct SigRows<'a, 'b> {
    db: &'a Computing<'b, DeclRead>,
    scope: &'a Scope,
}

impl SigRows<'_, '_> {
    fn arg_may_be_domain(&self, tr: TraitId, j: usize) -> Result<Got, DbError> {
        let roles = self.db.get::<RolesOf>(self.scope)?.0;
        let Some(domain) = roles.roles.domain else {
            return Ok(got(false));
        };
        let index = self.db.get::<ImplsOf>(self.scope)?.0;
        let mut live = index.ranked(tr).iter().map(|&k| index.imp(k));
        Ok(got(live.any(|im| im.takes_domain(j, domain))))
    }

    fn writes_cache(&self, f: FnId) -> Result<Got, DbError> {
        let owner = self.of_fn(f, &|d, _| got(d.cache_owner()))?;
        match owner.live::<Option<StructId>>() {
            Some(Some(s)) => self.of_struct(*s, &|x, _| got(x.cached.contains(&true))),
            Some(None) => Ok(got(false)),
            None => Ok(got(Gone)),
        }
    }

    fn sig(&self, item: Option<&cpl_base::ids::ItemId>) -> Result<Option<Arc<Signature>>, DbError> {
        let Some(i) = item else {
            return Ok(None);
        };
        Ok(Some(
            self.db
                .get::<SignatureOf>(&(self.scope.clone(), i.clone()))?
                .0,
        ))
    }
    fn owners(&self) -> Result<Arc<RowOwners>, DbError> {
        Ok(self.db.get::<RowOwnersOf>(self.scope)?.0)
    }
    fn of_fn(&self, f: FnId, p: &dyn Fn(&FnDecl, &FnFacts) -> Got) -> Result<Got, DbError> {
        let sig = self.sig(self.owners()?.of_fn(f))?;
        Ok(pick(sig.as_deref().map(|s| &s.fns[..]), f, p))
    }
    fn of_struct(
        &self,
        s: StructId,
        p: &dyn Fn(&StructDecl, &StructFacts) -> Got,
    ) -> Result<Got, DbError> {
        let sig = self.sig(self.owners()?.of_struct(s))?;
        Ok(pick(sig.as_deref().map(|x| &x.structs[..]), s, p))
    }
    fn of_trait(
        &self,
        t: TraitId,
        p: &dyn Fn(&TraitDecl, &TraitFacts) -> Got,
    ) -> Result<Got, DbError> {
        let sig = self.sig(self.owners()?.of_trait(t))?;
        Ok(pick(sig.as_deref().map(|x| &x.traits[..]), t, p))
    }
}

/// Row `id`'s answer by `pick`, when `rows` holds it.
fn pick<I: PartialEq, D, F>(
    rows: Option<&[(I, D, F)]>,
    id: I,
    pick: impl Fn(&D, &F) -> Got,
) -> Got {
    let row = rows.and_then(|rows| rows.iter().find(|(k, ..)| *k == id));
    row.map_or_else(|| got(Gone), |(_, d, f)| pick(d, f))
}

impl super::DbItems<'_> {
    /// Whether `decls` still declares `f`: an id kept from before an edit may name a fn it
    /// dropped. Recorded, so the answer reruns when `f` comes or goes.
    pub fn declares(&self, f: FnId) -> bool {
        self.read(Read::ItemsF(f))
            .and_then(Got::live::<FnDecl>)
            .is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpl_base::ids::ItemNo;

    /// Whether a read's argument names something in `decls`, so its view answers without panic.
    pub(super) trait Present {
        fn present(&self, d: &Decls) -> bool;
    }

    macro_rules! present_in {
        ($($t:ty => $f:ident;)*) => {
            $(impl Present for $t {
                fn present(&self, d: &Decls) -> bool {
                    d.$f.has(*self)
                }
            })*
        };
    }
    present_in! {
        FnId => fns;
        StructId => structs;
        TraitId => traits;
        cpl_items::decls::ContextId => contexts;
    }

    impl Present for Sym {
        fn present(&self, d: &Decls) -> bool {
            d.syms.find(*self).is_some()
        }
    }

    impl Present for ModId {
        fn present(&self, d: &Decls) -> bool {
            self.0 < d.views.len()
        }
    }

    /// Arguments that are values, not ids into `decls`.
    macro_rules! always_present {
        ($($t:ty),*) => {
            $(impl Present for $t {
                fn present(&self, _: &Decls) -> bool {
                    true
                }
            })*
        };
    }
    always_present!(
        usize,
        String,
        cpl_base::ids::ItemId,
        cpl_ty::ty::DomId,
        cpl_ty::ty::TopValueId
    );

    /// Each fn, struct and trait row and facts read answered from its item's signature is the
    /// read projected from all of `decls`.
    #[test]
    fn a_row_read_from_its_signature_is_the_row_decls_has() {
        let db = crate::tests::warm();
        let d = crate::front::queries::declared(&db, &Scope::Std).unwrap();
        let fn_reads: [fn(FnId) -> Read; 10] = [
            Read::ItemsF,
            Read::ItemsFnPlace,
            Read::FnFactsValueParams,
            Read::FnFactsDomainParams,
            Read::FnFactsMemoClear,
            Read::FnFactsRetHole,
            Read::FnFactsRefused,
            Read::FnFactsBodyRejected,
            Read::ItemErrorsFnErrors,
            Read::FnFactsWritesCache,
        ];
        let reads = (d.fns.ids().flat_map(|f| fn_reads.map(|r| r(f))))
            .chain(d.structs.ids().flat_map(|s| {
                [
                    Read::ItemsS(s),
                    Read::ItemsStructPlace(s),
                    Read::ItemErrorsStructErrors(s),
                ]
            }))
            .chain(d.traits.ids().flat_map(|t| {
                [
                    Read::ItemsT(t),
                    Read::ItemsTraitPlace(t),
                    Read::ItemErrorsTraitErrors(t),
                ]
            }))
            .chain([
                Read::ItemsStructIds(),
                Read::ItemsF(FnId(ItemNo(7))),
                Read::ItemsFnPlace(FnId(ItemNo(7))),
            ]);
        let modules = (0..d.module_names.len() + 1).map(ModId);
        let mod_reads = modules.map(Read::ItemErrorsModuleErrors);
        for r in reads.chain(mod_reads) {
            let got = db.get::<DeclRead>(&(Scope::Std, r.clone())).unwrap();
            assert!(got == r.project(&d), "{}", r.name());
        }
    }

    #[test]
    fn borrowed_rows_stay_in_their_query_answers_as_the_cache_grows() {
        use crate::db_items::DbItems;
        use cpl_items::views::Items;

        let db = crate::tests::warm();
        let d = crate::front::queries::declared(&db, &Scope::Std).unwrap();
        let items = DbItems::new(&db, &Scope::Std);
        let first = d.fns.ids().next().unwrap();
        let row = items.f(first);
        for id in d.fns.ids().take(128) {
            assert!(items.declares(id));
            assert!(items.f(id) == d.f(id));
        }
        let answer = db
            .get::<DeclRead>(&(Scope::Std, Read::ItemsF(first)))
            .unwrap();
        assert!(std::ptr::eq(row, answer.get::<FnDecl>().unwrap()));
        assert!(std::ptr::eq(row, items.f(first)));
        assert!(!items.declares(FnId(ItemNo(7))));
    }

    #[test]
    fn context_reads_follow_reordering_and_removal() {
        let db = crate::tests::warm();
        let roots = crate::Roots::std();
        let set = |src| Scope::Program(crate::tests::program(&db, src, &roots));
        let scope = set("context opt:\n    k: Int = 1\n");
        let declared = || crate::front::queries::declared(&db, &scope).unwrap();
        let d = declared();
        let id = d
            .contexts
            .ids()
            .find(|&id| d.contexts[id].name == "opt")
            .unwrap();
        let read = |r: Read| {
            let answer = db.get::<DeclRead>(&(scope.clone(), r.clone())).unwrap();
            assert!(answer == r.project(&declared()), "{}", r.name());
            answer
        };
        let key = read(Read::ItemsContextKey(id));
        let place = read(Read::ItemsContextPlace(id));
        let row = read(Read::ItemsContext(id));
        set("context first:\n    x: Int = 2\ncontext opt:\n    enabled: Bool = true\n");
        assert!(read(Read::ItemsContextKey(id)) == key);
        assert!(read(Read::ItemsContextPlace(id)) != place);
        assert!(read(Read::ItemsContext(id)) != row);
        set("");
        for r in [
            Read::ItemsContextKey(id),
            Read::ItemsContextPlace(id),
            Read::ItemsContext(id),
        ] {
            assert!(read(r) == got(Gone));
        }
    }

    /// A check kept from an earlier `decls` asks again about ids an edit removed: each read
    /// answers `Gone`, not a panic.
    #[test]
    fn a_read_of_an_id_decls_no_longer_has_answers_gone() {
        let d = Decls::default();
        let gone = got(Gone);
        assert!(Read::ItemsF(FnId(ItemNo(7))).project(&d) == gone);
        assert!(Read::ItemsS(StructId(ItemNo(7))).project(&d) == gone);
    }
}
