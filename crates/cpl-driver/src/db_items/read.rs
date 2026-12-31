//! The views a check reads, each a `decl_read(scope, read)` query answered from `decls(scope)`
//! and cut off by value (items.md 7a, I3a): a check depends on what it read, not on all of
//! `decls`.

use crate::front::answers::{ImplsOf, RowOwnersOf, SignatureOf};
use crate::linked::Scope;
use cpl_base::ids::ItemNo;
use cpl_base::log::{Topic, Val};
use cpl_base::show::{Names, Show, Shown};
use cpl_db::db::{Computing, DbError, Query};
use cpl_items::decls::{
    AliasId, ConstId, Decls, FnDecl, FnFacts, ModId, Role, RowOwners, Signature, StructDecl,
    StructFacts, TraitDecl, TraitFacts,
};
use cpl_items::sym::Sym;
use cpl_items::views;
use cpl_syntax::grammar::{Decorator, RoleMember};
use cpl_ty::ty::{FnId, StructId, TraitId, Ty};
use std::any::Any;
use std::sync::Arc;

/// Declares [`Read`], one variant per view method a `DbItems` answers, with the projection
/// `decl_read` answers it by: the view's answer, owned.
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
            fn project(&self, $d: &Decls) -> Got {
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
    // `true`; `Gone` when the name is not declared.
    SymsHas(a0: Sym) => true;
    TextsText(a0: Sym) => <Decls as views::Texts>::text(d, *a0).to_string();
    ItemsRangesAfter(a0: cpl_base::ids::ItemId) => <Decls as views::Items>::ranges_after(d, a0).into_iter().cloned().collect::<Vec<_>>();
    ItemsF(a0: FnId) => <Decls as views::Items>::f(d, *a0).clone();
    ItemsS(a0: StructId) => <Decls as views::Items>::s(d, *a0).clone();
    ItemsT(a0: TraitId) => <Decls as views::Items>::t(d, *a0).clone();
    ItemsStructIds() => <Decls as views::Items>::struct_ids(d);
    ItemsImplGroup(a0: TraitId, a1: Option<StructId>) => impl_group(d, *a0, *a1);
    ItemsImplsByTrait(a0: TraitId) => <Decls as views::Items>::impls_by_trait(d, *a0).to_vec();
    ItemsImplsByTraitHead(a0: TraitId, a1: Option<StructId>) => <Decls as views::Items>::impls_by_trait_head(d, *a0, *a1).to_vec();
    ItemsRanked(a0: TraitId) => <Decls as views::Items>::ranked(d, *a0).map(<[_]>::to_vec);
    ItemsImplsNamed(a0: Sym) => <Decls as views::Items>::impls_named(d, *a0).to_vec();
    ItemsImplTraits(a0: Ty) => <Decls as views::Items>::impl_traits(d, a0);
    ItemsImplRow(a0: cpl_items::decls::ImplId) => <Decls as views::Items>::impl_row(d, *a0);
    ItemsContextKey(a0: cpl_items::decls::ContextId) => <Decls as views::Items>::context_key(d, *a0).clone();
    ItemsContext(a0: cpl_items::decls::ContextId) => <Decls as views::Items>::context(d, *a0).clone();
    ItemsTopName(a0: cpl_ty::ty::TopValueId) => <Decls as views::Items>::top_name(d, *a0);
    ItemsDomRows(a0: cpl_ty::ty::DomId) => <Decls as views::Items>::dom_rows(d, a0);
    ItemsImplsNamedFor(a0: Sym, a1: views::RecvHead) => <Decls as views::Items>::impls_named_for(d, *a0, *a1);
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
    FnFactsOrderedParams(a0: FnId) => <Decls as views::FnFacts>::ordered_params(d, *a0).to_vec();
    FnFactsMemoClear(a0: FnId) => <Decls as views::FnFacts>::memo_clear(d, *a0);
    FnFactsRetHole(a0: FnId) => <Decls as views::FnFacts>::ret_hole(d, *a0);
    FnFactsRefused(a0: FnId) => <Decls as views::FnFacts>::refused(d, *a0);
    FnFactsBodyRejected(a0: FnId) => <Decls as views::FnFacts>::body_rejected(d, *a0);
    FnFactsArgMayBeDomain(a0: TraitId, a1: usize) => <Decls as views::FnFacts>::arg_may_be_domain(d, *a0, *a1);
    FnFactsPlacePair(a0: FnId) => <Decls as views::FnFacts>::place_pair(d, *a0);
    DomFactsTopDom(a0: Sym) => <Decls as views::DomFacts>::top_dom(d, *a0).cloned();
    DomFactsTopDomName(a0: cpl_ty::ty::DomId) => <Decls as views::DomFacts>::top_dom_name(d, a0);
    DomFactsFreshName(a0: cpl_ty::ty::DomId) => <Decls as views::DomFacts>::fresh_name(d, a0);
    DomFactsSeen(a0: ModId) => <Decls as views::DomFacts>::seen(d, *a0);
    TypeTablesTopType(a0: cpl_items::sym::Sym) => <Decls as views::TypeTables>::top_type(d, *a0).map(|(a, b)| (a.clone(), b.clone()));
}

/// Trait `tr`'s impls, each with whether a lookup may find it: what reading any one of them
/// depends on.
fn impl_group(
    d: &Decls,
    tr: TraitId,
    head: Option<StructId>,
) -> Vec<(cpl_items::decls::ImplId, cpl_items::decls::ImplDecl, bool)> {
    (<Decls as views::Items>::impls_by_trait_head(d, tr, head).iter())
        .map(|&k| {
            let im = <Decls as views::Items>::imp(d, k).clone();
            (k, im, <Decls as views::Items>::live(d, k))
        })
        .collect()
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
    /// The answer, when it is a `T`.
    pub(crate) fn get<T: 'static>(&self) -> Option<&T> {
        self.0.any().downcast_ref()
    }
}

/// The answer to a read whose argument names nothing in `decls`.
#[derive(PartialEq)]
struct Gone;

/// Whether a read's argument names something in `decls`, so its view answers without panic.
trait Present {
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
    cpl_items::decls::ImplId => impls;
    AliasId => aliases;
    ConstId => consts;
    cpl_items::decls::ContextId => contexts;
}

impl Present for Sym {
    fn present(&self, d: &Decls) -> bool {
        d.syms.find(*self).is_some()
    }
}

impl Present for views::RecvHead {
    fn present(&self, d: &Decls) -> bool {
        match self {
            views::RecvHead::Struct(s) => s.present(d),
            views::RecvHead::Unknown | views::RecvHead::Other => true,
        }
    }
}

impl Present for ModId {
    fn present(&self, d: &Decls) -> bool {
        self.0 < d.views.len()
    }
}

impl<T: Present> Present for Option<T> {
    fn present(&self, d: &Decls) -> bool {
        self.as_ref().is_none_or(|t| t.present(d))
    }
}

impl<T: Present> Present for Vec<T> {
    fn present(&self, d: &Decls) -> bool {
        self.iter().all(|t| t.present(d))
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
    bool,
    usize,
    String,
    Ty,
    Role,
    Decorator,
    RoleMember,
    ItemNo,
    cpl_base::ids::ItemId,
    cpl_ty::ty::DomId,
    cpl_ty::ty::TopValueId
);

fn got<T: PartialEq + Send + Sync + 'static>(t: T) -> Got {
    Got(Arc::new(t))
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
        if let Some(got) = from_signature(db, scope, r)? {
            return Ok(got);
        }
        if let Some(got) = from_impls(db, scope, r)? {
            return Ok(got);
        }
        let d = crate::front::queries::declared(db, scope)?;
        Ok(r.project(&d))
    }
}

/// A read of one impl lookup, answered from the scope's `impls`: a check depends on the lookups it
/// made, not on the whole index, which a body writing a record changes (items.md I5).
fn from_impls(db: &Computing<DeclRead>, scope: &Scope, r: &Read) -> Result<Option<Got>, DbError> {
    let impls = || -> Result<_, DbError> { Ok(db.get::<ImplsOf>(scope)?.0) };
    Ok(if let Read::ItemsImplsByTrait(tr) = r {
        Some(got(impls()?.by_trait(*tr).to_vec()))
    } else if let Read::ItemsImplsByTraitHead(tr, head) = r {
        Some(got(impls()?.by_trait_head(*tr, *head).to_vec()))
    } else if let Read::ItemsRanked(tr) = r {
        Some(got(Some(impls()?.ranked(*tr).to_vec())))
    } else if let Read::ItemsImplsNamed(name) = r {
        Some(got(impls()?.named(*name).to_vec()))
    } else if let Read::ItemsImplTraits(t) = r {
        Some(got(impls()?.traits_at(t)))
    } else {
        None
    })
}

/// A read of one fn's, struct's or trait's row or facts, answered from its item's `signature`, so
/// it stands through an edit to any other item (items.md 7a (j)).
fn from_signature(
    db: &Computing<DeclRead>,
    scope: &Scope,
    r: &Read,
) -> Result<Option<Got>, DbError> {
    let rows = SigRows { db, scope };
    // Every other read, and one of a row no item declares, projects from `decls`, which answers
    // each one; a read moves here as its item's answer holds it.
    Ok(if let Read::ItemsF(f) = r {
        Some(
            rows.of_fn(*f, &|d, _| got(d.clone()))?
                .unwrap_or_else(|| got(Gone)),
        )
    } else if let Read::ItemsS(s) = r {
        Some(
            rows.of_struct(*s, &|d, _| got(d.clone()))?
                .unwrap_or_else(|| got(Gone)),
        )
    } else if let Read::ItemsT(t) = r {
        Some(
            rows.of_trait(*t, &|d, _| got(d.clone()))?
                .unwrap_or_else(|| got(Gone)),
        )
    } else if let Read::ItemErrorsTraitErrors(t) = r {
        rows.of_trait(*t, &|_, x| got(x.errors.clone()))?
    } else if let Some(a) = fn_read(&rows, r)? {
        Some(a)
    } else if let Some(a) = struct_read(&rows, r)? {
        Some(a)
    } else {
        from_module_answer(db, scope, r)?
    })
}

/// A fn's read its signature answers, if it is one.
fn fn_read(rows: &SigRows, r: &Read) -> Result<Option<Got>, DbError> {
    Ok(if let Read::FnFactsValueParams(f) = r {
        rows.of_fn(*f, &|d, _| got(d.value_params.clone()))?
    } else if let Read::FnFactsDomainParams(f) = r {
        rows.of_fn(*f, &|_, x| got(x.domain_params.clone().unwrap_or_default()))?
    } else if let Read::FnFactsOrderedParams(f) = r {
        rows.of_fn(*f, &|_, x| {
            got(x.ordered_params.clone().unwrap_or_default())
        })?
    } else if let Read::FnFactsMemoClear(f) = r {
        rows.of_fn(*f, &|_, x| got(x.memo_clear))?
    } else if let Read::FnFactsRetHole(f) = r {
        rows.of_fn(*f, &|_, x| got(x.ret_hole))?
    } else if let Read::FnFactsRefused(f) = r {
        rows.of_fn(*f, &|_, x| got(x.refused))?
    } else if let Read::FnFactsBodyRejected(f) = r {
        rows.of_fn(*f, &|_, x| got(x.rejected_body))?
    } else if let Read::FnFactsWritesCache(f) = r {
        match rows.of_fn(*f, &|d, _| got(d.cache_owner()))? {
            Some(o) => match o.get::<Option<StructId>>().copied().flatten() {
                Some(s) => rows.of_struct(s, &|x, _| got(x.cached.contains(&true)))?,
                None => Some(got(false)),
            },
            None => None,
        }
    } else if let Read::ItemErrorsFnErrors(f) = r {
        rows.of_fn(*f, &|_, x| got(x.errors.clone()))?
    } else if let Read::FnFactsOverloads(f) = r {
        rows.of_fn(*f, &|_, x| got(x.overloads.clone()))?
    } else if let Read::FnFactsPlacePair(f) = r {
        rows.of_fn(*f, &|_, x| got(x.place_pair))?
    } else if let Read::ItemsFnsOf(item) = r {
        let sig = rows.sig(Some(item))?;
        let mut fns: Vec<_> = sig.iter().flat_map(|s| &s.fns).collect();
        fns.sort_by_key(|(_, d, _)| d.at);
        Some(got(fns.iter().map(|(f, ..)| *f).collect::<Vec<FnId>>()))
    } else {
        None
    })
}

/// A struct's read its signature answers, if it is one.
fn struct_read(rows: &SigRows, r: &Read) -> Result<Option<Got>, DbError> {
    Ok(if let Read::ItemErrorsStructErrors(s) = r {
        rows.of_struct(*s, &|_, x| got(x.errors.clone()))?
    } else {
        None
    })
}

/// A scope's rows, each read from the signature of the item that declares it.
struct SigRows<'a, 'b> {
    db: &'a Computing<'b, DeclRead>,
    scope: &'a Scope,
}

impl SigRows<'_, '_> {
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
    fn of_fn(&self, f: FnId, p: &dyn Fn(&FnDecl, &FnFacts) -> Got) -> Result<Option<Got>, DbError> {
        let sig = self.sig(self.owners()?.of_fn(f))?;
        Ok(pick(sig.as_deref().map(|s| &s.fns[..]), f, p))
    }
    fn of_struct(
        &self,
        s: StructId,
        p: &dyn Fn(&StructDecl, &StructFacts) -> Got,
    ) -> Result<Option<Got>, DbError> {
        let sig = self.sig(self.owners()?.of_struct(s))?;
        Ok(pick(sig.as_deref().map(|x| &x.structs[..]), s, p))
    }
    fn of_trait(
        &self,
        t: TraitId,
        p: &dyn Fn(&TraitDecl, &TraitFacts) -> Got,
    ) -> Result<Option<Got>, DbError> {
        let sig = self.sig(self.owners()?.of_trait(t))?;
        Ok(pick(sig.as_deref().map(|x| &x.traits[..]), t, p))
    }
}

/// Row `id`'s answer by `pick`, when `rows` holds it.
fn pick<I: PartialEq, D, F>(
    rows: Option<&[(I, D, F)]>,
    id: I,
    pick: impl Fn(&D, &F) -> Got,
) -> Option<Got> {
    let (_, d, f) = rows?.iter().find(|(k, ..)| *k == id)?;
    Some(pick(d, f))
}

/// A read of one module's errors, answered from its `module_answer`.
fn from_module_answer(
    db: &Computing<DeclRead>,
    scope: &Scope,
    r: &Read,
) -> Result<Option<Got>, DbError> {
    let Read::ItemErrorsModuleErrors(m) = r else {
        return Ok(None);
    };
    let a = db.get::<crate::front::answers::ModuleAnswerOf>(&(scope.clone(), m.0))?;
    Ok(Some(
        (a.0.as_ref().as_ref()).map_or_else(|| got(Gone), |a| got(a.errors.clone())),
    ))
}

impl super::DbItems<'_> {
    /// Whether `decls` still declares `f`: an id kept from before an edit may name a fn it
    /// dropped. Recorded, so the answer reruns when `f` comes or goes.
    pub fn declares(&self, f: FnId) -> bool {
        self.read_once(|s| &mut s.0, f, Read::ItemsF);
        self.whole().fns.has(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each fn, struct and trait row and facts read answered from its item's signature is the
    /// read projected from all of `decls`.
    #[test]
    fn a_row_read_from_its_signature_is_the_row_decls_has() {
        let db = crate::tests::warm();
        let d = crate::front::queries::declared(&db, &Scope::Std).unwrap();
        let fn_reads: [fn(FnId) -> Read; 10] = [
            Read::ItemsF,
            Read::FnFactsValueParams,
            Read::FnFactsDomainParams,
            Read::FnFactsOrderedParams,
            Read::FnFactsMemoClear,
            Read::FnFactsRetHole,
            Read::FnFactsRefused,
            Read::FnFactsBodyRejected,
            Read::ItemErrorsFnErrors,
            Read::FnFactsWritesCache,
        ];
        let reads = (d.fns.ids().flat_map(|f| fn_reads.map(|r| r(f))))
            .chain(
                d.structs
                    .ids()
                    .flat_map(|s| [Read::ItemsS(s), Read::ItemErrorsStructErrors(s)].into_iter()),
            )
            .chain(
                d.traits
                    .ids()
                    .flat_map(|t| [Read::ItemsT(t), Read::ItemErrorsTraitErrors(t)]),
            )
            .chain([Read::ItemsF(FnId(ItemNo(7)))]);
        let modules = (0..d.module_names.len() + 1).map(ModId);
        let mod_reads = modules.map(Read::ItemErrorsModuleErrors);
        for r in reads.chain(mod_reads) {
            let got = db.get::<DeclRead>(&(Scope::Std, r.clone())).unwrap();
            assert!(got == r.project(&d), "{}", r.name());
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
        assert!(Read::TextsText(Sym::of("nope")).project(&d) == gone);
        assert!(Read::SymsHas(Sym::of("nope")).project(&d) == gone);
    }
}
