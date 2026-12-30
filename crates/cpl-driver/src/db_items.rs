//! The declarations a check reads, read lazily: a check that reads none of the whole-program
//! views depends on no `decls` answer (items.md 7a, I3). Each view reads today's `decls(root)`
//! until its per-item query replaces it.

use crate::front::queries::{Declared, StdDeclared};
mod read;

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
use read::{DeclRead, Read};
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};

/// `scope`'s declarations, read from the db the first time a view needs them.
pub(crate) struct DbItems<'a> {
    db: &'a Db,
    scope: Scope,
    whole: OnceLock<Arc<Decls>>,
    /// Each `Read` recorded, by its hash.
    read: Mutex<BTreeMap<u64, Vec<Read>>>,
    basics: OnceLock<Arc<BasicsOf>>,
}

/// What every check reads before its body: the names, the program's module and its top-level
/// values, each equal across an edit that adds no name and no top-level value.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct BasicsOf {
    syms: cpl_items::sym::Syms,
    program: ModId,
    top_values: Vec<cpl_items::decls::TopValue>,
    dom_keys: Vec<cpl_ty::ty::DomId>,
    fresh_doms: Vec<(cpl_ty::ty::DomId, String)>,
}

impl Show for BasicsOf {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.count("names", self.syms.len());
        out.count("top_values", self.top_values.len());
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
        Ok(Shared(Arc::new(BasicsOf {
            syms: d.syms.clone(),
            program: d.program,
            top_values: d.top_values.to_vec(),
            dom_keys: d.dom_keys.clone(),
            fresh_doms: d.fresh_doms.clone(),
        })))
    }
}

impl<'a> DbItems<'a> {
    pub fn new(db: &'a Db, scope: &Scope) -> Self {
        DbItems {
            db,
            scope: scope.clone(),
            whole: OnceLock::new(),
            read: Mutex::default(),
            basics: OnceLock::new(),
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
    /// Records that the check read `r`, once per check.
    fn read(&self, r: Read) {
        let mut h = std::hash::DefaultHasher::new();
        r.hash(&mut h);
        let first = (self.read.lock()).is_ok_and(|mut seen| {
            let same = seen.entry(h.finish()).or_default();
            let first = !same.contains(&r);
            if first {
                same.push(r.clone());
            }
            first
        });
        if first {
            let _ = self.db.get::<DeclRead>(&(self.scope.clone(), r));
        }
    }
    /// The domains decls declares, and the `domain C`s fns' results bind, with their names.
    pub fn domains(&self) -> (&[cpl_ty::ty::DomId], &[(cpl_ty::ty::DomId, String)]) {
        let b = self.basics();
        (&b.dom_keys, &b.fresh_doms)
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
            syms: &b.syms,
            program: b.program,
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
        self.read(Read::PathsPath(no));
        <Decls as cpl_items::paths::Paths>::path(self.whole(), no)
    }
}

impl views::Items for DbItems<'_> {
    fn ranges_after(&self, item: &cpl_base::ids::ItemId) -> Vec<&cpl_items::decls::TopRange> {
        self.read(Read::ItemsRangesAfter(item.clone()));
        <Decls as views::Items>::ranges_after(self.whole(), item)
    }
    fn f(&self, id: FnId) -> &FnDecl {
        self.read(Read::ItemsF(id));
        <Decls as views::Items>::f(self.whole(), id)
    }
    fn s(&self, id: StructId) -> &StructDecl {
        self.read(Read::ItemsS(id));
        <Decls as views::Items>::s(self.whole(), id)
    }
    fn t(&self, id: TraitId) -> &TraitDecl {
        self.read(Read::ItemsT(id));
        <Decls as views::Items>::t(self.whole(), id)
    }
    fn struct_ids(&self) -> Vec<StructId> {
        self.read(Read::ItemsStructIds());
        <Decls as views::Items>::struct_ids(self.whole())
    }
    fn imp(&self, i: cpl_items::decls::ImplId) -> &ImplDecl {
        self.read(Read::ItemsImp(i));
        <Decls as views::Items>::imp(self.whole(), i)
    }
    fn impl_row(&self, i: cpl_items::decls::ImplId) -> usize {
        self.read(Read::ItemsImplRow(i));
        <Decls as views::Items>::impl_row(self.whole(), i)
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
        self.read(Read::ItemsTopName(g));
        <Decls as views::Items>::top_name(self.whole(), g)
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
        self.read(Read::ItemsDomRows(k.clone()));
        <Decls as views::Items>::dom_rows(self.whole(), k)
    }
    fn ranked(&self, tr: TraitId) -> Option<&[cpl_items::decls::ImplId]> {
        self.read(Read::ItemsRanked(tr));
        <Decls as views::Items>::ranked(self.whole(), tr)
    }
    fn impls_named(&self, name: Sym) -> &[cpl_items::decls::ImplId] {
        self.read(Read::ItemsImplsNamed(name));
        <Decls as views::Items>::impls_named(self.whole(), name)
    }
    fn live(&self, i: cpl_items::decls::ImplId) -> bool {
        self.read(Read::ItemsLive(i));
        <Decls as views::Items>::live(self.whole(), i)
    }
    fn fns_of(&self, item: &cpl_base::ids::ItemId) -> &[FnId] {
        self.read(Read::ItemsFnsOf(item.clone()));
        <Decls as views::Items>::fns_of(self.whole(), item)
    }
    fn impl_traits(&self, t: &Ty) -> Vec<TraitId> {
        self.read(Read::ItemsImplTraits(t.clone()));
        <Decls as views::Items>::impl_traits(self.whole(), t)
    }
    fn fn_place(&self, f: FnId) -> usize {
        self.read(Read::ItemsFnPlace(f));
        <Decls as views::Items>::fn_place(self.whole(), f)
    }
    fn struct_place(&self, s: StructId) -> usize {
        self.read(Read::ItemsStructPlace(s));
        <Decls as views::Items>::struct_place(self.whole(), s)
    }
    fn trait_place(&self, t: TraitId) -> usize {
        self.read(Read::ItemsTraitPlace(t));
        <Decls as views::Items>::trait_place(self.whole(), t)
    }
    fn context_place(&self, c: cpl_items::decls::ContextId) -> usize {
        self.read(Read::ItemsContextPlace(c));
        <Decls as views::Items>::context_place(self.whole(), c)
    }
}

impl views::Names for DbItems<'_> {
    fn named(&self, m: ModId, name: Sym) -> Option<Named> {
        self.read(Read::NamesNamed(m, name));
        <Decls as views::Names>::named(self.whole(), m, name)
    }
    fn export(&self, m: ModId, name: Sym) -> Option<(Named, bool)> {
        self.read(Read::NamesExport(m, name));
        <Decls as views::Names>::export(self.whole(), m, name)
    }
    fn is_ambiguous(&self, m: ModId, name: Sym) -> bool {
        self.read(Read::NamesIsAmbiguous(m, name));
        <Decls as views::Names>::is_ambiguous(self.whole(), m, name)
    }
    fn free_form(&self, m: ModId, name: Sym) -> Option<(TraitId, Sym)> {
        self.read(Read::NamesFreeForm(m, name));
        <Decls as views::Names>::free_form(self.whole(), m, name)
    }
    fn top_value(&self, m: ModId, name: Sym) -> Option<cpl_ty::ty::TopValueId> {
        self.read(Read::NamesTopValue(m, name));
        <Decls as views::Names>::top_value(self.whole(), m, name)
    }
    fn names(&self, m: ModId) -> Vec<(Sym, Named)> {
        self.read(Read::NamesNames(m));
        <Decls as views::Names>::names(self.whole(), m)
    }
    fn exporters(&self, name: Sym) -> Vec<ModId> {
        self.read(Read::NamesExporters(name));
        <Decls as views::Names>::exporters(self.whole(), name)
    }
    fn module_name(&self, m: ModId) -> &str {
        self.read(Read::NamesModuleName(m));
        <Decls as views::Names>::module_name(self.whole(), m)
    }
    fn of_program(&self, m: ModId) -> bool {
        self.read(Read::NamesOfProgram(m));
        <Decls as views::Names>::of_program(self.whole(), m)
    }
    fn statements(&self, m: ModId) -> &[cpl_base::ids::ItemId] {
        self.read(Read::NamesStatements(m));
        <Decls as views::Names>::statements(self.whole(), m)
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
        self.read(Read::FnFactsWritesCache(f));
        <Decls as views::FnFacts>::writes_cache(self.whole(), f)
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
        self.read(Read::FnFactsMemoClear(f));
        <Decls as views::FnFacts>::memo_clear(self.whole(), f)
    }
    fn ret_hole(&self, f: FnId) -> bool {
        self.read(Read::FnFactsRetHole(f));
        <Decls as views::FnFacts>::ret_hole(self.whole(), f)
    }
    fn refused(&self, f: FnId) -> bool {
        self.read(Read::FnFactsRefused(f));
        <Decls as views::FnFacts>::refused(self.whole(), f)
    }
    fn body_rejected(&self, f: FnId) -> bool {
        self.read(Read::FnFactsBodyRejected(f));
        <Decls as views::FnFacts>::body_rejected(self.whole(), f)
    }
    fn arg_may_be_domain(&self, tr: TraitId, j: usize) -> bool {
        self.read(Read::FnFactsArgMayBeDomain(tr, j));
        <Decls as views::FnFacts>::arg_may_be_domain(self.whole(), tr, j)
    }
    fn place_pair(&self, f: FnId) -> Option<FnId> {
        self.read(Read::FnFactsPlacePair(f));
        <Decls as views::FnFacts>::place_pair(self.whole(), f)
    }
}

impl views::RoleStructs for DbItems<'_> {
    fn role_struct(&self, r: Role) -> Option<StructId> {
        self.read(Read::RoleStructsRoleStruct(r));
        <Decls as views::RoleStructs>::role_struct(self.whole(), r)
    }
}

impl views::RoleRows for DbItems<'_> {
    fn role_trait(&self, r: Role) -> Option<TraitId> {
        self.read(Read::RoleRowsRoleTrait(r));
        <Decls as views::RoleRows>::role_trait(self.whole(), r)
    }
    fn role_fn(&self, r: Role) -> Option<FnId> {
        self.read(Read::RoleRowsRoleFn(r));
        <Decls as views::RoleRows>::role_fn(self.whole(), r)
    }
    fn marked(&self, f: FnId, d: Decorator) -> bool {
        self.read(Read::RoleRowsMarked(f, d));
        <Decls as views::RoleRows>::marked(self.whole(), f, d)
    }
    fn binary_operator(&self, op: Sym) -> Option<FnId> {
        self.read(Read::RoleRowsBinaryOperator(op));
        <Decls as views::RoleRows>::binary_operator(self.whole(), op)
    }
    fn unary_operator(&self, op: Sym) -> Option<FnId> {
        self.read(Read::RoleRowsUnaryOperator(op));
        <Decls as views::RoleRows>::unary_operator(self.whole(), op)
    }
    fn operator_traits(&self, op: Sym) -> Vec<TraitId> {
        self.read(Read::RoleRowsOperatorTraits(op));
        <Decls as views::RoleRows>::operator_traits(self.whole(), op)
    }
    fn operator_method(&self, tr: TraitId) -> Option<(Sym, FnId)> {
        self.read(Read::RoleRowsOperatorMethod(tr));
        <Decls as views::RoleRows>::operator_method(self.whole(), tr)
    }
    fn literal_trait(&self, op: Sym) -> Option<TraitId> {
        self.read(Read::RoleRowsLiteralTrait(op));
        <Decls as views::RoleRows>::literal_trait(self.whole(), op)
    }
    fn walk(&self, tr: TraitId) -> Option<(Sym, FnId)> {
        self.read(Read::RoleRowsWalk(tr));
        <Decls as views::RoleRows>::walk(self.whole(), tr)
    }
    fn own_walk(&self, tr: TraitId) -> Option<(Sym, FnId)> {
        self.read(Read::RoleRowsOwnWalk(tr));
        <Decls as views::RoleRows>::own_walk(self.whole(), tr)
    }
    fn role_member(&self, m: RoleMember) -> Option<(Sym, FnId)> {
        self.read(Read::RoleRowsRoleMember(m));
        <Decls as views::RoleRows>::role_member(self.whole(), m)
    }
    fn is_operator_trait(&self, tr: TraitId) -> bool {
        self.read(Read::RoleRowsIsOperatorTrait(tr));
        <Decls as views::RoleRows>::is_operator_trait(self.whole(), tr)
    }
    fn operator_of(&self, tr: TraitId) -> Option<Sym> {
        self.read(Read::RoleRowsOperatorOf(tr));
        <Decls as views::RoleRows>::operator_of(self.whole(), tr)
    }
}

impl views::MarkSearches for DbItems<'_> {
    fn index_fns(&self, on: &Ty) -> &[FnId] {
        self.read(Read::MarkSearchesIndexFns(on.clone()));
        <Decls as views::MarkSearches>::index_fns(self.whole(), on)
    }
    fn index_key(&self, params: usize) -> Option<StructId> {
        self.read(Read::MarkSearchesIndexKey(params));
        <Decls as views::MarkSearches>::index_key(self.whole(), params)
    }
    fn index_view(&self, s: StructId) -> bool {
        self.read(Read::MarkSearchesIndexView(s));
        <Decls as views::MarkSearches>::index_view(self.whole(), s)
    }
    fn coercion(&self, from: StructId, to: StructId, lent: bool) -> Option<FnId> {
        self.read(Read::MarkSearchesCoercion(from, to, lent));
        <Decls as views::MarkSearches>::coercion(self.whole(), from, to, lent)
    }
    fn view(&self, from: StructId) -> Option<FnId> {
        self.read(Read::MarkSearchesView(from));
        <Decls as views::MarkSearches>::view(self.whole(), from)
    }
    fn marked_from_op(&self, s: StructId) -> &[FnId] {
        self.read(Read::MarkSearchesMarkedFromOp(s));
        <Decls as views::MarkSearches>::marked_from_op(self.whole(), s)
    }
    fn traces(&self, f: FnId) -> bool {
        self.read(Read::MarkSearchesTraces(f));
        <Decls as views::MarkSearches>::traces(self.whole(), f)
    }
    fn pattern_of(&self, s: StructId) -> Option<FnId> {
        self.read(Read::MarkSearchesPatternOf(s));
        <Decls as views::MarkSearches>::pattern_of(self.whole(), s)
    }
}

impl views::Shapes for DbItems<'_> {
    fn n_sets(&self, s: StructId) -> usize {
        self.read(Read::ShapesNSets(s));
        <Decls as views::Shapes>::n_sets(self.whole(), s)
    }
    fn value_params(&self, s: StructId) -> &[usize] {
        self.read(Read::ShapesValueParams(s));
        <Decls as views::Shapes>::value_params(self.whole(), s)
    }
    fn n_params(&self, s: StructId) -> usize {
        self.read(Read::ShapesNParams(s));
        <Decls as views::Shapes>::n_params(self.whole(), s)
    }
    fn struct_defaults(&self, s: StructId) -> Option<&Vec<Option<Ty>>> {
        self.read(Read::ShapesStructDefaults(s));
        <Decls as views::Shapes>::struct_defaults(self.whole(), s)
    }
    fn owned_params(&self, s: StructId) -> Vec<(usize, &str, Ty)> {
        self.read(Read::ShapesOwnedParams(s));
        <Decls as views::Shapes>::owned_params(self.whole(), s)
    }
    fn by_arity(&self, s: StructId, n: usize) -> StructId {
        self.read(Read::ShapesByArity(s, n));
        <Decls as views::Shapes>::by_arity(self.whole(), s, n)
    }
    fn tuple(&self, n: usize) -> Option<StructId> {
        self.read(Read::ShapesTuple(n));
        <Decls as views::Shapes>::tuple(self.whole(), n)
    }
    fn record(&self, fields: &[Sym]) -> Option<StructId> {
        self.read(Read::ShapesRecord(fields.to_vec()));
        <Decls as views::Shapes>::record(self.whole(), fields)
    }
    fn record_fields(&self, s: StructId) -> Option<Vec<Sym>> {
        self.read(Read::ShapesRecordFields(s));
        <Decls as views::Shapes>::record_fields(self.whole(), s)
    }
    fn field_names(&self, s: StructId) -> Vec<Sym> {
        self.read(Read::ShapesFieldNames(s));
        <Decls as views::Shapes>::field_names(self.whole(), s)
    }
    fn member(&self, m: Sym) -> Option<StructId> {
        self.read(Read::ShapesMember(m));
        <Decls as views::Shapes>::member(self.whole(), m)
    }
    fn variant(&self, e: StructId, name: Sym) -> Option<usize> {
        self.read(Read::ShapesVariant(e, name));
        <Decls as views::Shapes>::variant(self.whole(), e, name)
    }
    fn variants(&self, e: StructId) -> Vec<Sym> {
        self.read(Read::ShapesVariants(e));
        <Decls as views::Shapes>::variants(self.whole(), e)
    }
}

impl views::Methods for DbItems<'_> {
    fn methods_named(&self, name: Sym) -> &[FnId] {
        self.read(Read::MethodsMethodsNamed(name));
        <Decls as views::Methods>::methods_named(self.whole(), name)
    }
    fn method_names(&self) -> Vec<Sym> {
        self.read(Read::MethodsMethodNames());
        <Decls as views::Methods>::method_names(self.whole())
    }
    fn shaped(&self, s: StructId, name: Sym) -> &[FnId] {
        self.read(Read::MethodsShaped(s, name));
        <Decls as views::Methods>::shaped(self.whole(), s, name)
    }
    fn traits_declaring(&self, name: Sym) -> Vec<TraitId> {
        self.read(Read::MethodsTraitsDeclaring(name));
        <Decls as views::Methods>::traits_declaring(self.whole(), name)
    }
    fn renamed_from(&self, name: &str) -> Vec<FnId> {
        self.read(Read::MethodsRenamedFrom(name.to_string()));
        <Decls as views::Methods>::renamed_from(self.whole(), name)
    }
    fn trait_fns(&self, tr: TraitId) -> Vec<(Sym, FnId)> {
        self.read(Read::MethodsTraitFns(tr));
        <Decls as views::Methods>::trait_fns(self.whole(), tr)
    }
}

impl views::DomFacts for DbItems<'_> {
    fn top_dom(&self, name: Sym) -> Option<&Ty> {
        self.read(Read::DomFactsTopDom(name));
        <Decls as views::DomFacts>::top_dom(self.whole(), name)
    }
    fn top_dom_name(&self, c: &cpl_ty::ty::DomId) -> Option<Sym> {
        self.read(Read::DomFactsTopDomName(c.clone()));
        <Decls as views::DomFacts>::top_dom_name(self.whole(), c)
    }
    fn fresh_dom(&self, c: &cpl_ty::ty::DomId) -> bool {
        self.read(Read::DomFactsFreshDom(c.clone()));
        <Decls as views::DomFacts>::fresh_dom(self.whole(), c)
    }
    fn seen(&self, m: ModId) -> bool {
        self.read(Read::DomFactsSeen(m));
        <Decls as views::DomFacts>::seen(self.whole(), m)
    }
}

impl views::TypeTables for DbItems<'_> {
    fn alias(&self, id: AliasId) -> &AliasDecl {
        self.read(Read::TypeTablesAlias(id));
        <Decls as views::TypeTables>::alias(self.whole(), id)
    }
    fn konst(&self, id: ConstId) -> &LibConst {
        self.read(Read::TypeTablesKonst(id));
        <Decls as views::TypeTables>::konst(self.whole(), id)
    }
    fn core_type(&self, n: cpl_items::sym::Sym) -> Option<cpl_items::decls::CoreType> {
        self.read(Read::TypeTablesCoreType(n));
        <Decls as views::TypeTables>::core_type(self.whole(), n)
    }
    fn top_value(
        &self,
        name: cpl_items::sym::Sym,
    ) -> Option<(cpl_ty::ty::TopValueId, cpl_items::decls::TopValue)> {
        self.read(Read::TypeTablesTopValue(name));
        <Decls as views::TypeTables>::top_value(self.whole(), name)
    }
    fn operator(&self, op: cpl_items::sym::Sym) -> Option<FnId> {
        self.read(Read::TypeTablesOperator(op));
        <Decls as views::TypeTables>::operator(self.whole(), op)
    }
    fn getter(&self, m: cpl_items::sym::Sym) -> Option<FnId> {
        self.read(Read::TypeTablesGetter(m));
        <Decls as views::TypeTables>::getter(self.whole(), m)
    }
    fn top_type(&self, name: cpl_items::sym::Sym) -> Option<(&cpl_base::ids::ItemId, &Ty)> {
        self.read(Read::TypeTablesTopType(name));
        <Decls as views::TypeTables>::top_type(self.whole(), name)
    }
}

impl views::TopLevel for DbItems<'_> {
    fn top_values(&self, m: ModId) -> &[cpl_items::decls::TopValue] {
        let b = self.basics();
        match m == b.program {
            true => &b.top_values,
            false => &[],
        }
    }
}

/// A check of one item over the declarations it reads (items.md 7a, I3): the declared domains,
/// with no program seed.
pub(crate) fn alone_checker<'a>(
    cx: crate::CheckCx<'a, DbItems<'_>>,
    build: crate::Build,
) -> cpl_check::Checker<'a> {
    let (keys, fresh) = cx.d.domains();
    let mut c = cpl_check::Checker::new(&cx, build);
    for k in keys {
        c.declared_dom(k.clone());
    }
    for (i, name) in fresh {
        c.fresh_dom(i.clone(), name);
    }
    c
}
