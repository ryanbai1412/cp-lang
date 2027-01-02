//! Views over keyed declaration answers. Each check keeps its own append-only
//! cache so that later reads can borrow an answer without another db lookup.

use crate::front::answers::Lookup;
use cpl_items::decls::{MarkKey, MarkMatches};
mod impl_read;
mod module_read;
pub(crate) mod read;
mod seed;
pub(crate) use seed::{seeded, DeclSeed};
mod doms;
pub(crate) use doms::top_checker;
mod tables;
pub(crate) use tables::DeclTablesOf;
use tables::TableAsk;
mod tops;

use crate::linked::Scope;
use cpl_base::ids::ItemNo;
use cpl_base::log::Topic;
use cpl_base::msg::Msg;
use cpl_base::show::{Names, Show, Shown};
use cpl_db::db::{Computing, Db, DbError, Query, Shared};
use cpl_items::decls::{
    AliasDecl, AliasId, ConstId, FnDecl, ImplDecl, LibConst, ModId, Role, StructDecl, TraitDecl,
};
use cpl_items::sym::Sym;
use cpl_items::views;
use cpl_syntax::grammar::{Decorator, RoleMember};
use cpl_ty::ty::{FnId, StructId, TraitId, Ty};
use impl_read::ImplAsk;
use module_read::{ModuleAsk, ModulePart, ModuleRead, RowAsk, RowPart, RowRead};
use read::{DeclRead, Got, Read};
use std::sync::{Arc, OnceLock};

type Answers<K> = elsa::sync::FrozenMap<K, Box<Option<Got>>>;

pub(crate) struct DbItems<'a> {
    db: &'a Db,
    scope: Scope,
    /// Each answer lives for the view's lifetime. Insertions never invalidate
    /// earlier borrows. Fetch outside the map lock because queries can recurse.
    reads: Answers<Read>,
    impl_asks: Answers<ImplAsk>,
    basics: OnceLock<Arc<BasicsOf>>,
    tables: Answers<TableAsk>,
}

/// Every check needs the program module. Names and domains have separate queries.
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
            reads: Default::default(),
            impl_asks: Default::default(),
            basics: OnceLock::new(),
            tables: Default::default(),
        }
    }
    fn cached<'view, Q, K>(&self, answers: &'view Answers<K>, key: K) -> Option<&'view Got>
    where
        Q: Query<Key = (Scope, K), Value = Got>,
        K: Clone + Eq + std::hash::Hash,
    {
        if let Some(answer) = answers.get(&key) {
            return answer.as_ref();
        }
        let got = self.db.get::<Q>(&(self.scope.clone(), key.clone()));
        let answer = crate::answered::answered(self.db, got.map(Some));
        answers.insert(key, Box::new(answer)).as_ref()
    }

    fn read(&self, r: Read) -> Option<&Got> {
        self.cached::<DeclRead, _>(&self.reads, r)
    }

    /// A row reference requires a live id. Callers with an id retained
    /// across edits first check `declares`.
    fn row<T: 'static>(&self, r: Read) -> &T {
        let name = r.name();
        self.read(r)
            .and_then(Got::live::<T>)
            .unwrap_or_else(|| panic!("missing declaration for {name}"))
    }

    fn slice<T: 'static>(&self, r: Read) -> &[T] {
        self.read(r)
            .and_then(Got::live::<Vec<T>>)
            .map_or(&[], Vec::as_slice)
    }

    fn answer<T: Clone + Default + 'static>(&self, r: Read) -> T {
        self.read(r)
            .and_then(Got::live::<T>)
            .cloned()
            .unwrap_or_default()
    }
    fn operator(&self, op: Sym, binary: bool) -> Option<FnId> {
        let fns = self.table::<Vec<(Sym, FnId)>>(TableAsk::OperatorFns(op))?;
        let traits = self.table::<Vec<TraitId>>(TableAsk::OperatorTraits(op))?;
        views::operator_fn_in(self, fns, traits.iter().copied(), op, binary)
    }
    /// The core's struct a record with fields `names` is, keyed by them (items.md 2c).
    fn record_id(&self, names: &[&str]) -> Option<StructId> {
        let (home, salt) = self.table::<(cpl_base::ids::ItemId, u64)>(TableAsk::RecordHome)?;
        Some(cpl_items::records::record_id(home, *salt, names))
    }
    fn head(&self, s: StructId) -> Option<Arc<cpl_items::sig::StructHead>> {
        let got = self
            .db
            .get::<crate::front::answers::StructHeadOf>(&(self.scope.clone(), s));
        let got = got.map(|h| Option::clone(&h.0).map(Arc::new));
        crate::answered::answered(self.db, got)
    }
    /// The part of a module's answer `ask` reads.
    fn module_part(&self, ask: ModuleAsk) -> ModulePart {
        let got = self.db.get::<ModuleRead>(&(self.scope.clone(), ask));
        crate::answered::answered(self.db, got)
    }
    /// The top-level value `id` names.
    pub(crate) fn top_value_at(
        &self,
        id: cpl_ty::ty::TopValueId,
    ) -> Option<cpl_items::decls::TopValue> {
        let got = self
            .db
            .get::<tops::TopValueAt>(&(self.scope.clone(), tops::TopAt(id)));
        crate::answered::answered(self.db, got).0
    }
    /// The part of a row `ask` reads.
    fn row_part(&self, ask: RowAsk) -> RowPart {
        let got = self.db.get::<RowRead>(&(self.scope.clone(), ask));
        crate::answered::answered(self.db, got)
    }
    fn lookup(&self, key: MarkKey) -> MarkMatches {
        let got = self.db.get::<Lookup>(&(self.scope.clone(), key));
        crate::answered::answered(self.db, got)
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
            syms: self,
            program: b.program,
        }
    }
}

impl cpl_items::paths::Paths for DbItems<'_> {
    fn path(&self, no: ItemNo) -> Option<String> {
        let RowPart::Path(path) = self.row_part(RowAsk::Path(no)) else {
            return None;
        };
        Some(path)
    }
}

impl views::Items for DbItems<'_> {
    fn index_view(&self, s: StructId) -> bool {
        !self.lookup(MarkKey::IndexView(s)).fns.is_empty()
    }
    fn ranges_after(&self, item: &cpl_base::ids::ItemId) -> Vec<&cpl_items::decls::TopRange> {
        self.slice(Read::ItemsRangesAfter(item.clone()))
            .iter()
            .collect()
    }
    fn f(&self, id: FnId) -> &FnDecl {
        self.row(Read::ItemsF(id))
    }
    fn s(&self, id: StructId) -> &StructDecl {
        self.row(Read::ItemsS(id))
    }
    fn t(&self, id: TraitId) -> &TraitDecl {
        self.row(Read::ItemsT(id))
    }
    fn struct_ids(&self) -> Vec<StructId> {
        self.answer(Read::ItemsStructIds())
    }
    fn imp(&self, i: cpl_items::decls::ImplId) -> &ImplDecl {
        &self.impl_decl(i).0
    }
    fn impl_row(&self, i: cpl_items::decls::ImplId) -> usize {
        self.ask_impls::<usize>(ImplAsk::Row(i))
            .copied()
            .expect("missing impl row")
    }
    fn context_key(&self, id: cpl_items::decls::ContextId) -> &cpl_base::ids::ItemKey {
        self.row(Read::ItemsContextKey(id))
    }
    fn context(&self, id: cpl_items::decls::ContextId) -> &cpl_items::decls::ContextDecl {
        self.row(Read::ItemsContext(id))
    }
    fn top_name(&self, g: cpl_ty::ty::TopValueId) -> Option<Sym> {
        self.answer(Read::ItemsTopName(g))
    }
    fn impls_by_trait(&self, tr: TraitId) -> &[cpl_items::decls::ImplId] {
        self.impl_ids(ImplAsk::ByTrait(tr))
    }
    fn impls_by_trait_head(
        &self,
        tr: TraitId,
        head: Option<StructId>,
    ) -> &[cpl_items::decls::ImplId] {
        self.impl_ids(ImplAsk::ByTraitHead(tr, head))
    }
    fn dom_rows(&self, k: &cpl_ty::ty::DomId) -> Vec<ImplDecl> {
        self.answer(Read::ItemsDomRows(k.clone()))
    }
    fn ranked(&self, tr: TraitId) -> Option<&[cpl_items::decls::ImplId]> {
        Some(self.impl_ids(ImplAsk::Ranked(tr)))
    }
    fn impls_named(&self, name: Sym) -> &[cpl_items::decls::ImplId] {
        self.impl_ids(ImplAsk::Named(name))
    }
    fn impls_named_for(&self, name: Sym, head: views::RecvHead) -> Vec<ImplDecl> {
        self.ask_impls::<Vec<ImplDecl>>(ImplAsk::NamedFor(name, head))
            .cloned()
            .unwrap_or_default()
    }
    fn live(&self, i: cpl_items::decls::ImplId) -> bool {
        self.impl_decl(i).1
    }
    fn fns_of(&self, item: &cpl_base::ids::ItemId) -> &[FnId] {
        self.slice(Read::ItemsFnsOf(item.clone()))
    }
    fn impl_traits(&self, t: &Ty) -> Vec<TraitId> {
        let mut out = self
            .ask_impls::<Vec<TraitId>>(ImplAsk::Traits(t.clone()))
            .cloned()
            .unwrap_or_default();
        out.sort_by_key(|&tr| views::Items::trait_place(self, tr));
        out.dedup();
        out
    }
    fn fn_place(&self, f: FnId) -> usize {
        self.answer(Read::ItemsFnPlace(f))
    }
    fn struct_place(&self, s: StructId) -> usize {
        self.answer(Read::ItemsStructPlace(s))
    }
    fn trait_place(&self, t: TraitId) -> usize {
        self.answer(Read::ItemsTraitPlace(t))
    }
    fn context_place(&self, c: cpl_items::decls::ContextId) -> usize {
        self.answer(Read::ItemsContextPlace(c))
    }
}

impl views::ItemErrors for DbItems<'_> {
    fn fn_errors(&self, f: FnId) -> &[Msg] {
        self.slice(Read::ItemErrorsFnErrors(f))
    }
    fn struct_errors(&self, s: StructId) -> &[Msg] {
        self.slice(Read::ItemErrorsStructErrors(s))
    }
    fn trait_errors(&self, t: TraitId) -> &[Msg] {
        self.slice(Read::ItemErrorsTraitErrors(t))
    }
    fn module_errors(&self, m: ModId) -> &[Msg] {
        self.slice(Read::ItemErrorsModuleErrors(m))
    }
}

impl views::FnFacts for DbItems<'_> {
    fn writes_cache(&self, f: FnId) -> bool {
        self.answer(Read::FnFactsWritesCache(f))
    }
    fn overloads(&self, first: FnId) -> &[FnId] {
        self.slice(Read::FnFactsOverloads(first))
    }
    fn domain_params(&self, f: FnId) -> &[usize] {
        self.slice(Read::FnFactsDomainParams(f))
    }
    fn value_params(&self, f: FnId) -> &[usize] {
        self.slice(Read::FnFactsValueParams(f))
    }
    fn memo_clear(&self, f: FnId) -> Option<FnId> {
        self.answer(Read::FnFactsMemoClear(f))
    }
    fn ret_hole(&self, f: FnId) -> bool {
        self.answer(Read::FnFactsRetHole(f))
    }
    fn refused(&self, f: FnId) -> bool {
        self.answer(Read::FnFactsRefused(f))
    }
    fn body_rejected(&self, f: FnId) -> bool {
        self.answer(Read::FnFactsBodyRejected(f))
    }
    fn arg_may_be_domain(&self, tr: TraitId, j: usize) -> bool {
        self.answer(Read::FnFactsArgMayBeDomain(tr, j))
    }
    fn place_pair(&self, f: FnId) -> Option<FnId> {
        self.answer(Read::FnFactsPlacePair(f))
    }
}

impl views::RoleStructs for DbItems<'_> {
    fn role_struct(&self, r: Role) -> Option<StructId> {
        self.table(TableAsk::RoleStruct(r)).copied()
    }
}

impl views::RoleRows for DbItems<'_> {
    fn role_trait(&self, r: Role) -> Option<TraitId> {
        self.table(TableAsk::RoleTrait(r)).copied()
    }
    fn role_fn(&self, r: Role) -> Option<FnId> {
        self.table(TableAsk::RoleFn(r)).copied()
    }
    fn marked(&self, f: FnId, d: Decorator) -> bool {
        matches!(self.row_part(RowAsk::Marked(f, d)), RowPart::Flag(true))
    }
    fn binary_operator(&self, op: Sym) -> Option<FnId> {
        self.operator(op, true)
    }
    fn unary_operator(&self, op: Sym) -> Option<FnId> {
        self.operator(op, false)
    }
    fn operator_traits(&self, op: Sym) -> Vec<TraitId> {
        self.table(TableAsk::OperatorTraits(op))
            .cloned()
            .unwrap_or_default()
    }
    fn operator_method(&self, tr: TraitId) -> Option<(Sym, FnId)> {
        views::operator_method_in(self, tr)
    }
    fn literal_trait(&self, op: Sym) -> Option<TraitId> {
        self.table(TableAsk::LiteralTrait(op)).copied()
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
        self.operator_of(tr).is_some()
    }
    fn operator_of(&self, tr: TraitId) -> Option<Sym> {
        self.table(TableAsk::OperatorOf(tr)).copied()
    }
}

impl views::MarkSearches for DbItems<'_> {
    fn lookup_mark(&self, key: MarkKey) -> MarkMatches {
        self.lookup(key)
    }
    fn traces(&self, f: FnId) -> bool {
        matches!(self.row_part(RowAsk::Traces(f)), RowPart::Flag(true))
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
        self.table(TableAsk::Tuple(n)).copied()
    }
    fn record(&self, fields: &[Sym]) -> Option<StructId> {
        let names: Vec<&str> = (fields.iter())
            .map(|f| views::Texts::text(self, *f))
            .collect();
        let s = self.record_id(&names)?;
        self.head(s).is_some_and(|h| h.record).then_some(s)
    }
    fn record_fields(&self, s: StructId) -> Option<Vec<Sym>> {
        let h = self.head(s)?;
        h.record.then(|| h.fields.clone())
    }
    fn field_names(&self, s: StructId) -> Vec<Sym> {
        self.head(s).map_or_else(Vec::new, |h| h.fields.clone())
    }
    fn member(&self, m: Sym) -> Option<StructId> {
        self.table(TableAsk::Member(m)).copied()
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
        self.slice(Read::MethodsNamed(name))
    }
    fn method_names(&self) -> Vec<Sym> {
        self.answer(Read::MethodNames())
    }
    fn shaped(&self, s: StructId, name: Sym) -> &[FnId] {
        let row = views::Items::s(self, s);
        row.shaped.get(&name).map_or(&[], Vec::as_slice)
    }
    fn traits_declaring(&self, name: Sym) -> Vec<TraitId> {
        self.answer(Read::TraitsDeclaring(name))
    }
    fn renamed_from(&self, name: &str) -> Vec<FnId> {
        self.answer(Read::RenamedFrom(name.to_owned()))
    }
    fn trait_fns(&self, tr: TraitId) -> Vec<(Sym, FnId)> {
        let row = views::Items::t(self, tr);
        let mut fns: Vec<_> = row.methods.iter().map(|(&n, &m)| (n, m)).collect();
        fns.sort_by_key(|&(_, m)| views::Items::f(self, m).at);
        fns
    }
}

impl views::TypeTables for DbItems<'_> {
    fn alias(&self, id: AliasId) -> Arc<AliasDecl> {
        let RowPart::Alias(a) = self.row_part(RowAsk::Alias(id)) else {
            panic!("alias {id:?} a check names has no row");
        };
        a
    }
    fn konst(&self, id: ConstId) -> Arc<LibConst> {
        let RowPart::Const(c) = self.row_part(RowAsk::Const(id)) else {
            panic!("const {id:?} a check names has no row");
        };
        c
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
        views::Names::top_bindings(self, name)
            .pop()
            .map(|v| (v.id, v))
    }
    fn operator(&self, op: cpl_items::sym::Sym) -> Option<FnId> {
        views::RoleRows::binary_operator(self, op)
    }
    fn getter(&self, m: cpl_items::sym::Sym) -> Option<FnId> {
        views::count_getter(self, self.table(TableAsk::DomainTrait).copied(), m)
    }
    fn top_type(&self, name: cpl_items::sym::Sym) -> Option<(cpl_base::ids::ItemId, Ty)> {
        self.table(TableAsk::TopType(name)).cloned()
    }
}

impl views::Signatures for DbItems<'_> {
    fn sym(&self, text: &str) -> Option<cpl_items::sym::Sym> {
        cpl_items::sym::SymLookup::get(self, text)
    }
    fn traits_with(&self, name: cpl_items::sym::Sym) -> Vec<TraitId> {
        self.answer(Read::TraitsDeclaring(name))
    }
}
