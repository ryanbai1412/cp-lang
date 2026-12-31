//! The declarations a check reads, read lazily: a check that reads none of the whole-program
//! views depends on no `decls` answer (items.md 7a, I3). Each view reads today's `decls(root)`
//! until its per-item query replaces it.

use crate::front::queries::{Declared, StdDeclared};
pub(crate) mod read;
mod seed;
pub(crate) use seed::{seeded, DeclSeed};
mod doms;
pub(crate) use doms::alone_checker;
use doms::{DomKeys, DomKeysOf};
mod tops;
use tops::{TopValues, TopValuesOf};

use crate::linked::Scope;
use cpl_base::ids::ItemNo;
use cpl_base::log::Topic;
use cpl_base::msg::Msg;
use cpl_base::show::{Names, Show, Shown};
use cpl_db::db::{Computing, Db, DbError, Query, Shared};
use cpl_items::decls::{
    AliasDecl, AliasId, ConstId, Decls, FnDecl, ImplDecl, LibConst, ModId, Named, Role, StructDecl,
    TraitDecl,
};
use cpl_items::sym::Sym;
use cpl_items::views;
use cpl_syntax::grammar::{Decorator, RoleMember};
use cpl_ty::ty::{FnId, StructId, TraitId, Ty};
use read::{DeclRead, Got, Read};
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};

/// `scope`'s declarations, read from the db the first time a view needs them.
/// Each `Read` a check made, by its hash, with its answer.
type Recorded = BTreeMap<u64, Vec<(Read, Option<Got>)>>;
/// One set of [`DbItems::decls_read`].
type DeclsRead<K> =
    fn(&mut (BTreeSet<FnId>, BTreeSet<StructId>, BTreeSet<TraitId>)) -> &mut BTreeSet<K>;

pub(crate) struct DbItems<'a> {
    db: &'a Db,
    scope: Scope,
    whole: OnceLock<Arc<Decls>>,
    /// Each `Read` recorded, by its hash.
    read: Mutex<Recorded>,
    /// The impls whose group (`impl_group`) is recorded.
    impls: Mutex<BTreeSet<cpl_items::decls::ImplId>>,
    /// The fns, structs and traits whose decl is recorded: ordered lookups, no hash of a
    /// [`Read`], for the reads a check makes most (std's: `f` 12M, `t` 6M).
    decls_read: Mutex<(BTreeSet<FnId>, BTreeSet<StructId>, BTreeSet<TraitId>)>,
    basics: OnceLock<Arc<BasicsOf>>,
    marks: OnceLock<Arc<cpl_items::decls::MarkIndex>>,
    methods: OnceLock<Arc<cpl_items::decls::MethodIndex>>,
    top_values: OnceLock<Arc<TopValuesOf>>,
    /// The names whose [`Read::SymsHas`] is recorded, by id.
    syms_read: Mutex<BTreeSet<u64>>,
}

/// What every check reads before its body: the program's module and its domains, equal across
/// an edit that adds no domain. Names are read one by one ([`Read::SymsHas`]) and top-level
/// values on their own ([`TopValues`]), so a new name or `let` reruns no check by these.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct BasicsOf {
    program: ModId,
}

impl Show for BasicsOf {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.count("program", self.program.0);
    }
}

/// `decl_basics(scope)`: `decls`' [`BasicsOf`], cut off by value, so a check that reads only
/// these and per-item answers stands through a signature edit elsewhere.
pub(crate) struct Basics;
impl Query for Basics {
    type Key = Scope;
    type Value = Shared<BasicsOf>;
    const NAME: &'static str = "decl_basics";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, scope: &Scope) -> Result<Self::Value, DbError> {
        let d = crate::front::queries::declared(db, scope)?;
        Ok(Shared(Arc::new(BasicsOf { program: d.program })))
    }
}

impl<'a> DbItems<'a> {
    pub fn new(db: &'a Db, scope: &Scope) -> Self {
        DbItems {
            db,
            scope: scope.clone(),
            whole: OnceLock::new(),
            read: Mutex::default(),
            impls: Mutex::default(),
            decls_read: Mutex::default(),
            basics: OnceLock::new(),
            marks: OnceLock::new(),
            methods: OnceLock::new(),
            top_values: OnceLock::new(),
            syms_read: Mutex::default(),
        }
    }
    /// Today's `decls(root)`, which `decls` answers without fail: it reads no query that may
    /// read it back. Read uncounted: every view that reads it first records its [`Read`].
    fn whole(&self) -> &Decls {
        self.whole.get_or_init(|| {
            let got = match &self.scope {
                Scope::Program(root) => self.db.get_covered::<Declared>(root).map(|s| s.0),
                Scope::Std => self.db.get_covered::<StdDeclared>(&()).map(|s| s.0),
            };
            crate::answered::answered_or(self.db, got, Arc::default())
        })
    }
    /// Records that the check read `r`, once per check, and gives its answer.
    fn read(&self, r: Read) -> Option<Got> {
        let mut h = std::hash::DefaultHasher::new();
        r.hash(&mut h);
        let key = h.finish();
        let seen = |r: &Read| -> Option<Option<Got>> {
            let read = self.read.lock().ok()?;
            let same = read.get(&key)?;
            same.iter().find(|(s, _)| s == r).map(|(_, g)| g.clone())
        };
        if let Some(got) = seen(&r) {
            return got;
        }
        let got = self.db.get::<DeclRead>(&(self.scope.clone(), r.clone()));
        let got = crate::answered::answered_or(self.db, got.map(Some), None);
        if let Ok(mut read) = self.read.lock() {
            read.entry(key).or_default().push((r, got.clone()));
        }
        got
    }
    /// `r`'s answer, recorded, or `whole`'s when `decl_read` gave none.
    /// Records the group of impl `i`, its trait's impls: a check scanning a trait's impls
    /// reads one group, not each impl (std's check made 13M impl reads, 4.6M of them db reads).
    /// Its key comes from `i`'s own decl, which that group holds: an edit that moves or
    /// drops `i` changes the group recorded.
    fn impl_group(&self, i: cpl_items::decls::ImplId) {
        if self.impls.lock().is_ok_and(|s| s.contains(&i)) {
            return;
        }
        let im = <Decls as views::Items>::imp(self.whole(), i);
        let head = if let Ty::Struct(s, ..) = im.for_ {
            Some(s)
        } else {
            None
        };
        self.read(Read::ItemsImplGroup(im.trait_.tr, head));
        if let Ok(mut s) = self.impls.lock() {
            s.insert(i);
        }
    }
    /// Records `read(r(k))` once, in `pick`'s set of [`DbItems::decls_read`].
    fn read_once<K: Ord + Copy>(&self, pick: DeclsRead<K>, k: K, r: fn(K) -> Read) {
        if (self.decls_read.lock()).is_ok_and(|mut s| pick(&mut s).contains(&k)) {
            return;
        }
        self.read(r(k));
        if let Ok(mut s) = self.decls_read.lock() {
            pick(&mut s).insert(k);
        }
    }
    fn answer<T: Clone + 'static>(&self, r: Read, whole: impl FnOnce(&Decls) -> T) -> T {
        match self.read(r).as_ref().and_then(Got::get::<T>) {
            Some(t) => t.clone(),
            None => whole(self.whole()),
        }
    }
    /// Struct `s`'s head, read alone.
    /// The fns and traits the scope's roles, operators and literals name.
    fn roles(&self) -> Arc<cpl_items::sig::RoleTable> {
        let got = (self.db).get::<crate::front::answers::RolesOf>(&self.scope);
        crate::answered::answered_or(self.db, got.map(|r| r.0), Arc::default())
    }
    /// The structs the scope's roles, tuples and `@member` names claim.
    fn claims(&self) -> Arc<cpl_items::sig::StructClaims> {
        let got = (self.db).get::<crate::front::answers::StructClaimsOf>(&self.scope);
        crate::answered::answered_or(self.db, got.map(|r| r.0), Arc::default())
    }
    /// The records the scope sees, by their fields and by their struct.
    fn records(&self) -> Arc<cpl_items::records::RecordIds> {
        let got = (self.db).get::<crate::front::answers::RecordIdsOf>(&self.scope);
        crate::answered::answered_or(self.db, got.map(|r| r.0), Arc::default())
    }
    fn head(&self, s: StructId) -> Option<Arc<cpl_items::sig::StructHead>> {
        let got = self
            .db
            .get::<crate::front::answers::StructHeadOf>(&(self.scope.clone(), s));
        let got = got.map(|h| Option::clone(&h.0).map(Arc::new));
        crate::answered::answered(self.db, got)
    }
    /// The domains decls declares, and the `domain C`s fns' results bind, with their names.
    pub fn domains(&self) -> Arc<DomKeysOf> {
        let got = self.db.get::<DomKeys>(&self.scope).map(|s| s.0);
        crate::answered::answered(self.db, got)
    }
    /// The program's module, as `decl_basics` answers it.
    pub(crate) fn program(&self) -> ModId {
        self.basics().program
    }
    /// `p` of module `m`'s answer: its name, view, exports and statements.
    fn module<T: Default>(
        &self,
        m: ModId,
        p: impl FnOnce(&cpl_items::decls::ModuleAnswer) -> T,
    ) -> T {
        let got =
            (self.db).get::<crate::front::answers::ModuleAnswerOf>(&(self.scope.clone(), m.0));
        let a = crate::answered::answered_or(self.db, got.map(|a| a.0), Arc::default());
        Option::as_ref(&a).map_or_else(T::default, p)
    }
    /// The trait and method a plain call of fn `f` is, as `f`'s item's signature says.
    fn free_form_of(&self, f: FnId) -> Option<(TraitId, Sym)> {
        let owners = (self.db).get::<crate::front::answers::RowOwnersOf>(&self.scope);
        let owners = crate::answered::answered_or(self.db, owners.map(|o| o.0), Arc::default());
        let item = owners.of_fn(f)?.clone();
        let sig = (self.db).get::<crate::front::answers::SignatureOf>(&(self.scope.clone(), item));
        let sig = crate::answered::answered_or(self.db, sig.map(|s| Some(s.0)), None)?;
        (sig.fns.iter())
            .find(|r| r.0 == f)
            .and_then(|r| r.2.free_form)
    }
    /// The searches the scope's fns' marks serve.
    fn marks(&self) -> &cpl_items::decls::MarkIndex {
        self.marks.get_or_init(|| {
            let got = (self.db).get::<crate::front::answers::MarksOf>(&self.scope);
            crate::answered::answered_or(self.db, got.map(|m| m.0), Arc::default())
        })
    }
    /// What a member name finds across the scope's fns and traits.
    fn method_index(&self) -> &cpl_items::decls::MethodIndex {
        self.methods.get_or_init(|| {
            let got = (self.db).get::<crate::front::answers::MethodsOf>(&self.scope);
            crate::answered::answered_or(self.db, got.map(|m| m.0), Arc::default())
        })
    }
    fn basics(&self) -> &BasicsOf {
        self.basics.get_or_init(|| {
            let got = self.db.get::<Basics>(&self.scope).map(|s| s.0);
            crate::answered::answered(self.db, got)
        })
    }
}

impl crate::check_cx::ItemViews for DbItems<'_> {
    fn views(&self) -> cpl_check::Views<'_> {
        let b = self.basics();
        cpl_check::Views {
            items: self,
            names: self,
            item_errors: self,
            facts: self,
            rows: self,
            marks: self,
            role_structs: self,
            shapes: self,
            methods: self,
            doms: self,
            tables: self,
            top: self,
            syms: self,
            program: b.program,
        }
    }
}

impl cpl_items::sym::SymLookup for DbItems<'_> {
    fn get(&self, text: &str) -> Option<Sym> {
        self.has(Sym::of(text));
        self.whole().syms.get(text)
    }
    fn text(&self, s: Sym) -> &str {
        self.has(s);
        self.whole().syms.text(s)
    }
    fn find(&self, s: Sym) -> Option<&str> {
        self.has(s);
        self.whole().syms.find(s)
    }
}

impl DbItems<'_> {
    /// Records whether name `s` is declared, once per check: an id is its text's hash, so that
    /// is all a name read can see change.
    fn has(&self, s: Sym) {
        if (self.syms_read.lock()).is_ok_and(|r| r.contains(&s.0)) {
            return;
        }
        self.read(Read::SymsHas(s));
        if let Ok(mut r) = self.syms_read.lock() {
            r.insert(s.0);
        }
    }
}

impl views::Texts for DbItems<'_> {
    fn text(&self, s: Sym) -> &str {
        self.read(Read::TextsText(s));
        <Decls as views::Texts>::text(self.whole(), s)
    }
}

impl cpl_items::paths::Paths for DbItems<'_> {
    fn path(&self, no: ItemNo) -> Option<String> {
        self.answer(Read::PathsPath(no), |w| {
            <Decls as cpl_items::paths::Paths>::path(w, no)
        })
    }
}

impl views::Items for DbItems<'_> {
    fn ranges_after(&self, item: &cpl_base::ids::ItemId) -> Vec<&cpl_items::decls::TopRange> {
        self.read(Read::ItemsRangesAfter(item.clone()));
        <Decls as views::Items>::ranges_after(self.whole(), item)
    }
    fn f(&self, id: FnId) -> &FnDecl {
        self.read_once(|s| &mut s.0, id, Read::ItemsF);
        <Decls as views::Items>::f(self.whole(), id)
    }
    fn s(&self, id: StructId) -> &StructDecl {
        self.read_once(|s| &mut s.1, id, Read::ItemsS);
        <Decls as views::Items>::s(self.whole(), id)
    }
    fn t(&self, id: TraitId) -> &TraitDecl {
        self.read_once(|s| &mut s.2, id, Read::ItemsT);
        <Decls as views::Items>::t(self.whole(), id)
    }
    fn struct_ids(&self) -> Vec<StructId> {
        self.answer(Read::ItemsStructIds(), |w| {
            <Decls as views::Items>::struct_ids(w)
        })
    }
    fn imp(&self, i: cpl_items::decls::ImplId) -> &ImplDecl {
        self.impl_group(i);
        <Decls as views::Items>::imp(self.whole(), i)
    }
    fn impl_row(&self, i: cpl_items::decls::ImplId) -> usize {
        self.answer(Read::ItemsImplRow(i), |w| {
            <Decls as views::Items>::impl_row(w, i)
        })
    }
    fn context_key(&self, id: cpl_items::decls::ContextId) -> &cpl_base::ids::ItemKey {
        self.read(Read::ItemsContextKey(id));
        <Decls as views::Items>::context_key(self.whole(), id)
    }
    fn context(&self, id: cpl_items::decls::ContextId) -> &cpl_items::decls::ContextDecl {
        self.read(Read::ItemsContext(id));
        <Decls as views::Items>::context(self.whole(), id)
    }
    fn top_name(&self, g: cpl_ty::ty::TopValueId) -> Option<Sym> {
        self.answer(Read::ItemsTopName(g), |w| {
            <Decls as views::Items>::top_name(w, g)
        })
    }
    fn impls_by_trait(&self, tr: TraitId) -> &[cpl_items::decls::ImplId] {
        self.read(Read::ItemsImplsByTrait(tr));
        <Decls as views::Items>::impls_by_trait(self.whole(), tr)
    }
    fn impls_by_trait_head(
        &self,
        tr: TraitId,
        head: Option<StructId>,
    ) -> &[cpl_items::decls::ImplId] {
        self.read(Read::ItemsImplsByTraitHead(tr, head));
        <Decls as views::Items>::impls_by_trait_head(self.whole(), tr, head)
    }
    fn dom_rows(&self, k: &cpl_ty::ty::DomId) -> Vec<ImplDecl> {
        self.answer(Read::ItemsDomRows(k.clone()), |w| {
            <Decls as views::Items>::dom_rows(w, k)
        })
    }
    fn ranked(&self, tr: TraitId) -> Option<&[cpl_items::decls::ImplId]> {
        self.read(Read::ItemsRanked(tr));
        <Decls as views::Items>::ranked(self.whole(), tr)
    }
    fn impls_named(&self, name: Sym) -> &[cpl_items::decls::ImplId] {
        self.read(Read::ItemsImplsNamed(name));
        <Decls as views::Items>::impls_named(self.whole(), name)
    }
    fn impls_named_for(&self, name: Sym, head: views::RecvHead) -> Vec<ImplDecl> {
        self.answer(Read::ItemsImplsNamedFor(name, head), |w| {
            <Decls as views::Items>::impls_named_for(w, name, head)
        })
    }
    fn live(&self, i: cpl_items::decls::ImplId) -> bool {
        self.impl_group(i);
        <Decls as views::Items>::live(self.whole(), i)
    }
    fn fns_of(&self, item: &cpl_base::ids::ItemId) -> &[FnId] {
        self.read(Read::ItemsFnsOf(item.clone()));
        <Decls as views::Items>::fns_of(self.whole(), item)
    }
    fn impl_traits(&self, t: &Ty) -> Vec<TraitId> {
        self.answer(Read::ItemsImplTraits(t.clone()), |w| {
            <Decls as views::Items>::impl_traits(w, t)
        })
    }
    fn fn_place(&self, f: FnId) -> usize {
        self.answer(Read::ItemsFnPlace(f), |w| {
            <Decls as views::Items>::fn_place(w, f)
        })
    }
    fn struct_place(&self, s: StructId) -> usize {
        self.answer(Read::ItemsStructPlace(s), |w| {
            <Decls as views::Items>::struct_place(w, s)
        })
    }
    fn trait_place(&self, t: TraitId) -> usize {
        self.answer(Read::ItemsTraitPlace(t), |w| {
            <Decls as views::Items>::trait_place(w, t)
        })
    }
    fn context_place(&self, c: cpl_items::decls::ContextId) -> usize {
        self.answer(Read::ItemsContextPlace(c), |w| {
            <Decls as views::Items>::context_place(w, c)
        })
    }
}

impl views::Names for DbItems<'_> {
    fn named(&self, m: ModId, name: Sym) -> Option<Named> {
        self.module(m, |a| a.view.get(&name).copied())
    }
    fn export(&self, m: ModId, name: Sym) -> Option<(Named, bool)> {
        self.module(m, |a| a.exports.get(&name).copied())
    }
    fn is_ambiguous(&self, m: ModId, name: Sym) -> bool {
        self.module(m, |a| a.ambiguous.contains(&name))
    }
    fn free_form(&self, m: ModId, name: Sym) -> Option<(TraitId, Sym)> {
        let Named::Fn(f) = self.named(m, name)? else {
            return None;
        };
        self.free_form_of(f)
    }
    fn top_value(&self, m: ModId, name: Sym) -> Option<cpl_ty::ty::TopValueId> {
        let values = views::TopLevel::top_values(self, m);
        cpl_items::decls::top_value(values, name).map(|v| v.id)
    }
    fn names(&self, m: ModId) -> Vec<(Sym, Named)> {
        self.module(m, |a| {
            Vec::from_iter(a.view.in_name_order().map(|(n, x)| (n, *x)))
        })
    }
    fn exporters(&self, name: Sym) -> Vec<ModId> {
        self.answer(Read::NamesExporters(name), |w| {
            <Decls as views::Names>::exporters(w, name)
        })
    }
    fn module_name(&self, m: ModId) -> String {
        self.module(m, |a| a.name.clone())
    }
    fn of_program(&self, mut m: ModId) -> bool {
        loop {
            match self.module(m, |a| Some((a.program, a.within))) {
                Some((true, _)) => return true,
                Some((false, Some(w))) => m = w,
                Some((false, None)) | None => return false,
            }
        }
    }
    fn statements(&self, m: ModId) -> Vec<cpl_base::ids::ItemId> {
        self.module(m, |a| a.statements.clone())
    }
}

impl views::ItemErrors for DbItems<'_> {
    fn fn_errors(&self, f: FnId) -> &[Msg] {
        self.read(Read::ItemErrorsFnErrors(f));
        <Decls as views::ItemErrors>::fn_errors(self.whole(), f)
    }
    fn struct_errors(&self, s: StructId) -> &[Msg] {
        self.read(Read::ItemErrorsStructErrors(s));
        <Decls as views::ItemErrors>::struct_errors(self.whole(), s)
    }
    fn trait_errors(&self, t: TraitId) -> &[Msg] {
        self.read(Read::ItemErrorsTraitErrors(t));
        <Decls as views::ItemErrors>::trait_errors(self.whole(), t)
    }
    fn module_errors(&self, m: ModId) -> &[Msg] {
        self.read(Read::ItemErrorsModuleErrors(m));
        <Decls as views::ItemErrors>::module_errors(self.whole(), m)
    }
}

impl views::FnFacts for DbItems<'_> {
    fn writes_cache(&self, f: FnId) -> bool {
        self.answer(Read::FnFactsWritesCache(f), |w| {
            <Decls as views::FnFacts>::writes_cache(w, f)
        })
    }
    fn overloads(&self, first: FnId) -> &[FnId] {
        self.read(Read::FnFactsOverloads(first));
        <Decls as views::FnFacts>::overloads(self.whole(), first)
    }
    fn domain_params(&self, f: FnId) -> &[usize] {
        self.read(Read::FnFactsDomainParams(f));
        <Decls as views::FnFacts>::domain_params(self.whole(), f)
    }
    fn value_params(&self, f: FnId) -> &[usize] {
        self.read(Read::FnFactsValueParams(f));
        <Decls as views::FnFacts>::value_params(self.whole(), f)
    }
    fn ordered_params(&self, f: FnId) -> &[usize] {
        self.read(Read::FnFactsOrderedParams(f));
        <Decls as views::FnFacts>::ordered_params(self.whole(), f)
    }
    fn memo_clear(&self, f: FnId) -> Option<FnId> {
        self.answer(Read::FnFactsMemoClear(f), |w| {
            <Decls as views::FnFacts>::memo_clear(w, f)
        })
    }
    fn ret_hole(&self, f: FnId) -> bool {
        self.answer(Read::FnFactsRetHole(f), |w| {
            <Decls as views::FnFacts>::ret_hole(w, f)
        })
    }
    fn refused(&self, f: FnId) -> bool {
        self.answer(Read::FnFactsRefused(f), |w| {
            <Decls as views::FnFacts>::refused(w, f)
        })
    }
    fn body_rejected(&self, f: FnId) -> bool {
        self.answer(Read::FnFactsBodyRejected(f), |w| {
            <Decls as views::FnFacts>::body_rejected(w, f)
        })
    }
    fn arg_may_be_domain(&self, tr: TraitId, j: usize) -> bool {
        self.answer(Read::FnFactsArgMayBeDomain(tr, j), |w| {
            <Decls as views::FnFacts>::arg_may_be_domain(w, tr, j)
        })
    }
    fn place_pair(&self, f: FnId) -> Option<FnId> {
        self.answer(Read::FnFactsPlacePair(f), |w| {
            <Decls as views::FnFacts>::place_pair(w, f)
        })
    }
}

impl views::RoleStructs for DbItems<'_> {
    fn role_struct(&self, r: Role) -> Option<StructId> {
        self.claims().role(r)
    }
}

impl views::RoleRows for DbItems<'_> {
    fn role_trait(&self, r: Role) -> Option<TraitId> {
        self.roles().roles.trait_of(r)
    }
    fn role_fn(&self, r: Role) -> Option<FnId> {
        self.roles().role_fn(r)
    }
    fn marked(&self, f: FnId, d: Decorator) -> bool {
        self.marks().marked(f, d)
    }
    fn binary_operator(&self, op: Sym) -> Option<FnId> {
        let roles = self.roles();
        let traits = (roles.operators.iter())
            .filter(|(o, _)| *o == op)
            .map(|(_, t)| *t);
        views::operator_fn_in(self, &roles.op_fns, traits, op, true)
    }
    fn unary_operator(&self, op: Sym) -> Option<FnId> {
        let roles = self.roles();
        let traits = (roles.operators.iter())
            .filter(|(o, _)| *o == op)
            .map(|(_, t)| *t);
        views::operator_fn_in(self, &roles.op_fns, traits, op, false)
    }
    fn operator_traits(&self, op: Sym) -> Vec<TraitId> {
        let roles = self.roles();
        let of = roles.operators.iter().filter(|(o, _)| *o == op);
        of.map(|(_, t)| *t).collect()
    }
    fn operator_method(&self, tr: TraitId) -> Option<(Sym, FnId)> {
        views::operator_method_in(self, tr)
    }
    fn literal_trait(&self, op: Sym) -> Option<TraitId> {
        let roles = self.roles();
        (roles.literals.iter()).find_map(|(o, t)| (*o == op).then_some(*t))
    }
    fn walk(&self, tr: TraitId) -> Option<(Sym, FnId)> {
        views::walk_in(self, tr, false)
    }
    fn own_walk(&self, tr: TraitId) -> Option<(Sym, FnId)> {
        views::walk_in(self, tr, true)
    }
    fn role_member(&self, m: RoleMember) -> Option<(Sym, FnId)> {
        views::role_member_in(self, m)
    }
    fn is_operator_trait(&self, tr: TraitId) -> bool {
        self.roles().operators.iter().any(|(_, t)| *t == tr)
    }
    fn operator_of(&self, tr: TraitId) -> Option<Sym> {
        let roles = self.roles();
        (roles.operators.iter()).find_map(|(o, t)| (*t == tr).then_some(*o))
    }
}

impl views::MarkSearches for DbItems<'_> {
    fn index_fns(&self, on: &Ty) -> &[FnId] {
        self.marks().index_fns(on)
    }
    fn index_key(&self, params: usize) -> Option<StructId> {
        self.marks().index_keys.get(&params).copied()
    }
    fn index_view(&self, s: StructId) -> bool {
        self.marks().index_views.contains(&s)
    }
    fn coercion(&self, from: StructId, to: Option<StructId>, lent: bool) -> Option<FnId> {
        self.marks().coercion(from, to, lent)
    }
    fn view(&self, from: StructId) -> Option<FnId> {
        self.marks().views.get(&from).copied()
    }
    fn marked_from_op(&self, s: StructId) -> &[FnId] {
        self.marks().from_op.get(&s).map_or(&[][..], Vec::as_slice)
    }
    fn traces(&self, f: FnId) -> bool {
        self.roles().roles.trace.contains(&f)
    }
    fn pattern_of(&self, s: StructId) -> Option<FnId> {
        self.marks().pattern_of.get(&s).copied()
    }
}

impl views::Shapes for DbItems<'_> {
    fn n_sets(&self, s: StructId) -> usize {
        let got = self
            .db
            .get::<crate::front::answers::StructSetsOf>(&(self.scope.clone(), s));
        crate::answered::answered(self.db, got)
    }
    fn value_params(&self, s: StructId) -> Vec<usize> {
        self.head(s)
            .map_or_else(Vec::new, |h| h.value_params.clone())
    }
    fn n_params(&self, s: StructId) -> usize {
        self.head(s).map_or(0, |h| h.generics.len())
    }
    fn struct_defaults(&self, s: StructId) -> Option<Vec<Option<Ty>>> {
        let key = (self.scope.clone(), s);
        let got = self.db.get::<crate::front::answers::StructDefaultsOf>(&key);
        crate::answered::answered(self.db, got.map(|d| Option::clone(&d.0)))
    }
    fn owned_params(&self, s: StructId) -> Vec<(usize, String, Ty)> {
        let Some(h) = self.head(s) else {
            return Vec::new();
        };
        (h.owned.iter())
            .map(|(k, c, _)| (*k, h.generics[*k].clone(), c.clone()))
            .collect()
    }
    fn by_arity(&self, s: StructId, n: usize) -> StructId {
        let head = self.head(s);
        let arity = head
            .as_ref()
            .and_then(|h| h.arity.as_deref())
            .unwrap_or(&[]);
        arity.iter().find(|(_, k)| *k == n).map_or(s, |(o, _)| *o)
    }
    fn tuple(&self, n: usize) -> Option<StructId> {
        self.claims().tuples.get(&n).copied()
    }
    fn record(&self, fields: &[Sym]) -> Option<StructId> {
        let names: Vec<String> = (fields.iter())
            .map(|f| views::Texts::text(self, *f).to_string())
            .collect();
        self.records().by_fields.get(&names).copied()
    }
    fn record_fields(&self, s: StructId) -> Option<Vec<Sym>> {
        let records = self.records();
        Some(records.fields.get(&s)?.iter().map(|f| Sym::of(f)).collect())
    }
    fn field_names(&self, s: StructId) -> Vec<Sym> {
        self.head(s).map_or_else(Vec::new, |h| h.fields.clone())
    }
    fn member(&self, m: Sym) -> Option<StructId> {
        self.claims().member(m)
    }
    fn variant(&self, e: StructId, name: Sym) -> Option<usize> {
        self.head(e)?.variants.iter().position(|(v, _)| *v == name)
    }
    fn variants(&self, e: StructId) -> Vec<Sym> {
        self.head(e)
            .map_or_else(Vec::new, |h| h.variants.iter().map(|(v, _)| *v).collect())
    }
}

impl views::Methods for DbItems<'_> {
    fn methods_named(&self, name: Sym) -> &[FnId] {
        self.method_index().methods_named(name)
    }
    fn method_names(&self) -> Vec<Sym> {
        let mut names: Vec<Sym> = self.method_index().methods.keys().copied().collect();
        names.sort_by(|a, b| views::Texts::text(self, *a).cmp(views::Texts::text(self, *b)));
        names
    }
    fn shaped(&self, s: StructId, name: Sym) -> &[FnId] {
        let row = views::Items::s(self, s);
        row.shaped.get(&name).map_or(&[], Vec::as_slice)
    }
    fn traits_declaring(&self, name: Sym) -> Vec<TraitId> {
        self.method_index().traits_with(name)
    }
    fn renamed_from(&self, name: &str) -> Vec<FnId> {
        self.method_index().renamed_from(name)
    }
    fn trait_fns(&self, tr: TraitId) -> Vec<(Sym, FnId)> {
        let row = views::Items::t(self, tr);
        let mut fns: Vec<_> = row.methods.iter().map(|(&n, &m)| (n, m)).collect();
        fns.sort_by_key(|&(_, m)| views::Items::f(self, m).at);
        fns
    }
}

impl views::DomFacts for DbItems<'_> {
    fn top_dom(&self, name: Sym) -> Option<&Ty> {
        self.read(Read::DomFactsTopDom(name));
        <Decls as views::DomFacts>::top_dom(self.whole(), name)
    }
    fn top_dom_name(&self, c: &cpl_ty::ty::DomId) -> Option<Sym> {
        self.answer(Read::DomFactsTopDomName(c.clone()), |w| {
            <Decls as views::DomFacts>::top_dom_name(w, c)
        })
    }
    fn fresh_name(&self, c: &cpl_ty::ty::DomId) -> Option<String> {
        self.answer(Read::DomFactsFreshName(c.clone()), |w| {
            <Decls as views::DomFacts>::fresh_name(w, c)
        })
    }
    fn seen(&self, m: ModId) -> bool {
        self.answer(Read::DomFactsSeen(m), |w| {
            <Decls as views::DomFacts>::seen(w, m)
        })
    }
}

impl views::TypeTables for DbItems<'_> {
    fn alias(&self, id: AliasId) -> Arc<AliasDecl> {
        self.read(Read::TypeTablesAlias(id));
        <Decls as views::TypeTables>::alias(self.whole(), id)
    }
    fn konst(&self, id: ConstId) -> Arc<LibConst> {
        self.read(Read::TypeTablesKonst(id));
        <Decls as views::TypeTables>::konst(self.whole(), id)
    }
    fn node(&self, at: &cpl_base::ids::NodeRef) -> Option<cpl_syntax::SyntaxNode> {
        let got = self.db.get::<crate::front::items::ItemOf>(&at.item);
        let item = crate::answered::answered(self.db, got)?;
        cpl_items::syntax_ref::node_in(&cpl_syntax::SyntaxNode::new_root(item.green), at.node)
    }
    fn core_type(&self, n: cpl_items::sym::Sym) -> Option<cpl_items::decls::CoreType> {
        cpl_items::decls::CoreType::named(n)
    }
    fn top_value(
        &self,
        name: cpl_items::sym::Sym,
    ) -> Option<(cpl_ty::ty::TopValueId, cpl_items::decls::TopValue)> {
        let values = views::TopLevel::top_values(self, self.program());
        let v = cpl_items::decls::top_value(values, name)?;
        Some((v.id, v.clone()))
    }
    fn operator(&self, op: cpl_items::sym::Sym) -> Option<FnId> {
        views::RoleRows::binary_operator(self, op)
    }
    fn getter(&self, m: cpl_items::sym::Sym) -> Option<FnId> {
        let tr = self.roles().roles.domain?;
        let f = *views::Items::t(self, tr).methods.get(&m)?;
        views::Items::f(self, f).getter.then_some(f)
    }
    fn top_type(&self, name: cpl_items::sym::Sym) -> Option<(cpl_base::ids::ItemId, Ty)> {
        self.read(Read::TypeTablesTopType(name));
        <Decls as views::TypeTables>::top_type(self.whole(), name)
    }
}

impl views::Signatures for DbItems<'_> {
    fn sym(&self, text: &str) -> Option<cpl_items::sym::Sym> {
        cpl_items::sym::SymLookup::get(self, text)
    }
    fn traits_with(&self, name: cpl_items::sym::Sym) -> Vec<TraitId> {
        self.method_index().traits_with(name)
    }
}

impl views::TopLevel for DbItems<'_> {
    fn top_values(&self, m: ModId) -> &[cpl_items::decls::TopValue] {
        if m != self.basics().program {
            return &[];
        }
        let tv = self.top_values.get_or_init(|| {
            let got = self.db.get::<TopValues>(&self.scope).map(|s| s.0);
            crate::answered::answered(self.db, got)
        });
        &tv.0
    }
}
