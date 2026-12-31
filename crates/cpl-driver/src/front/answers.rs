//! Each scope's answers (items.md 7a (j)): an item's signature and a module's answer under the
//! program at a root, or under std alone, each cut off by value so a read of one item's rows
//! stands through an edit to another's.
use super::queries::{declared, Scope};
use super::std_answers::{StdItemRows, StdLibAnswers, StdModuleAnswer, StdOwnNames, StdSignature};
use super::*;
use cpl_items::decls::{ItemRows, ModId, ModuleAnswer, RowOwners, Signature};
use cpl_items::scope::{self, Kind, OwnNames};
use std::collections::{BTreeMap, BTreeSet};

mod impls;
pub(crate) use impls::ImplsOf;

/// `item_rows(scope)`: which rows of `decls(scope)` each item declares.
pub(crate) struct ItemRowsOf;
impl Query for ItemRowsOf {
    type Key = Scope;
    type Value = Shared<ItemRows>;
    const NAME: &'static str = "item_rows";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, scope: &Scope) -> Result<Shared<ItemRows>, DbError> {
        if let Scope::Std = scope {
            return db.get::<StdItemRows>(&());
        }
        Ok(Shared(Arc::new(ItemRows::of(&*declared(db, scope)?))))
    }
}

/// `signature((scope, item))`: `item`'s rows, facts and diagnostics under `scope`. A std item's
/// differ by scope when the program adds rows to it: impls a std trait or the core derives for
/// the program's records.
pub(crate) struct SignatureOf;
impl Query for SignatureOf {
    type Key = (Scope, ItemId);
    type Value = Shared<Signature>;
    const NAME: &'static str = "signature";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, (scope, item): &Self::Key) -> Result<Self::Value, DbError> {
        if let Scope::Std = scope {
            return db.get::<StdSignature>(item);
        }
        if !own_item(db, scope, item)? {
            return db.get::<StdSignature>(item);
        }
        let rows = db.get::<ItemRowsOf>(scope)?.0;
        Ok(Shared(Arc::new(
            rows.signature(&*declared(db, scope)?, item),
        )))
    }
}

/// Whether `item`'s signature under program `scope` is its own and not std's: a program item, or
/// a std item the program adds rows to.
fn own_item<Q: Query>(db: &Computing<Q>, scope: &Scope, item: &ItemId) -> Result<bool, DbError> {
    let lib = db.get::<StdLibAnswers>(&())?.0;
    if lib.items.binary_search(item).is_err() {
        return Ok(true);
    }
    let std = db.get::<StdSignature>(item)?.0;
    Ok(!db.get::<ItemRowsOf>(scope)?.0.holds_rows_of(item, &std))
}

/// The items of program `scope` whose signatures are their own (`own_item`).
fn own_items<Q: Query>(db: &Computing<Q>, scope: &Scope) -> Result<Vec<ItemId>, DbError> {
    let rows = db.get::<ItemRowsOf>(scope)?.0;
    let mut own = Vec::new();
    for item in rows.items() {
        if own_item(db, scope, item)? {
            own.push(item.clone());
        }
    }
    Ok(own)
}

/// `row_owners(scope)`: the item that declares each fn, struct and trait row under `scope`, read
/// from its items' signatures.
pub(crate) struct RowOwnersOf;
impl Query for RowOwnersOf {
    type Key = Scope;
    type Value = Shared<RowOwners>;
    const NAME: &'static str = "row_owners";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, scope: &Scope) -> Result<Self::Value, DbError> {
        let (mut owners, items) = match scope {
            Scope::Std => {
                let items = db.get::<StdLibAnswers>(&())?.0.items.clone();
                (RowOwners::default(), items)
            }
            Scope::Program(_) => {
                let std = db.get::<RowOwnersOf>(&Scope::Std)?.0;
                (RowOwners::clone(&std), own_items(db, scope)?)
            }
        };
        for item in &items {
            owners.add(
                item,
                &db.get::<SignatureOf>(&(scope.clone(), item.clone()))?.0,
            );
        }
        Ok(Shared(Arc::new(owners)))
    }
}

/// `module_answer((scope, m))`: module `m`'s names, exports, errors and statements under the
/// scope, or none when the scope has no module `m`.
pub(crate) struct ModuleAnswerOf;
impl Query for ModuleAnswerOf {
    /// The module by its number: `ModId` keys nothing.
    type Key = (Scope, usize);
    type Value = Shared<Option<ModuleAnswer>>;
    const NAME: &'static str = "module_answer";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, (scope, m): &Self::Key) -> Result<Self::Value, DbError> {
        // Std's own modules are its answers; the empty program module std alone is collected
        // with is not std's, and goes with that collect (I7).
        if let Scope::Std = scope {
            if *m < db.get::<StdLibAnswers>(&())?.0.modules {
                let a = ModuleAnswer::clone(&db.get::<StdModuleAnswer>(m)?.0);
                return Ok(Shared(Arc::new(Some(a))));
            }
        }
        let d = declared(db, scope)?;
        if *m >= d.views.len() {
            return Ok(Shared(Arc::new(None)));
        }
        let mut a = ModuleAnswer::of(&d, ModId(*m));
        // Std's own program module, collected with std alone, is none of std's (I7).
        if let Scope::Std = scope {
            return Ok(Shared(Arc::new(Some(a))));
        }
        let s = db.get::<ScopeOf>(&(scope.clone(), *m))?.0;
        a.view = s.view.clone();
        a.exports = s.exports.clone();
        a.ambiguous = s.ambiguous.clone();
        Ok(Shared(Arc::new(Some(a))))
    }
}

/// `own_names((scope, m))`: the names module `m` declares under `scope`. A std module's are
/// std's own, read once; a program's module's are read from its forms.
pub(crate) struct OwnNamesOf;
impl Query for OwnNamesOf {
    type Key = (Scope, usize);
    type Value = Shared<OwnNames>;
    const NAME: &'static str = "own_names";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, (scope, m): &Self::Key) -> Result<Self::Value, DbError> {
        let root = match scope {
            Scope::Std => return db.get::<StdOwnNames>(m),
            Scope::Program(root) => root,
        };
        let l = crate::front::load(db, root);
        let module = &l.modules[*m];
        let std = db.get::<StdIndexed>(&())?.names;
        if let Some(k) = std.iter().position(|n| *n == module.name) {
            let own = db.get::<StdOwnNames>(&k)?;
            let lib = db.get::<StdLibAnswers>(&())?.0;
            let (Some(c), Some(at)) = (lib.facts.core, &lib.layer.core_first) else {
                return Ok(own);
            };
            let records = db.get::<MadeRecords>(scope)?.0;
            if c.0 != k || records.shapes.is_empty() && records.rows.is_empty() {
                return Ok(own);
            }
            // The core also makes the records the program writes and std does not (items.md 2c).
            let mut syms = cpl_items::sym::Syms::default();
            let made = records.made(at, &mut syms);
            let salt = db.input::<crate::front::StdKeysSalt>(&())?.unwrap_or(0);
            let empty = cpl_items::decls::read::ModuleRead::default();
            let more = scope::own_names(
                &empty,
                (&made, &syms),
                Kind::Library,
                salt,
                &BTreeSet::new(),
            );
            let mut own = OwnNames::clone(&own.0);
            own.own.extend(more.own);
            own.public.extend(more.public);
            return Ok(Shared(Arc::new(own)));
        }
        let read = cpl_items::decls::read::read_module(module);
        let salt = db.input::<crate::front::StdKeysSalt>(&())?.unwrap_or(0);
        let none = BTreeSet::new();
        let made = (&[][..], &Default::default());
        let own = scope::own_names(&read, made, Kind::Library, salt, &none);
        if *m + 1 < l.modules.len() {
            return Ok(Shared(Arc::new(own)));
        }
        // The program's `@memo(word)` fns are statements when a module it loads has the table.
        let mut words: BTreeSet<String> = own.memo_tables.iter().map(|(w, _)| w.clone()).collect();
        for k in 0..*m {
            let o = db.get::<OwnNamesOf>(&(scope.clone(), k))?.0;
            words.extend(o.memo_tables.iter().map(|(w, _)| w.clone()));
        }
        let own = scope::own_names(&read, made, Kind::Program, salt, &words);
        Ok(Shared(Arc::new(own)))
    }
}

/// `made_records(scope)`: the record shapes, row bounds and `without` forms `scope` writes past
/// its base, bodies too: std's all, a program's those std does not write (R02.5.2, items.md 2c).
pub(crate) struct MadeRecords;
impl Query for MadeRecords {
    type Key = Scope;
    type Value = Shared<cpl_items::records::Records>;
    const NAME: &'static str = "made_records";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, scope: &Self::Key) -> Result<Self::Value, DbError> {
        use super::std_decls::{StdRecords, StdVariadics};
        use cpl_items::records::Records;
        let std = db.get::<StdIndexed>(&())?.names;
        let Scope::Program(root) = scope else {
            let per = (std.iter())
                .map(|n| Ok(db.get::<StdRecords>(n)?.0))
                .collect::<Result<Vec<_>, DbError>>()?;
            let per: Vec<_> = per.iter().map(|w| &**w).collect();
            let mut made = Records::past(&Records::default(), &per);
            for n in std.iter() {
                made.variadics
                    .extend(db.get::<StdVariadics>(n)?.0.iter().cloned());
            }
            return Ok(Shared(Arc::new(made)));
        };
        let base = db.get::<MadeRecords>(&Scope::Std)?.0;
        let written = db.get::<OwnWritten>(root)?.0;
        let mut made = Records::past(&base, &[&*written]);
        made.variadics = cpl_items::records::variadics(&own_modules(db, root, &std));
        Ok(Shared(Arc::new(made)))
    }
}

/// The program's own modules: every module it loads that std does not have.
fn own_modules<Q: Query>(
    db: &Computing<Q>,
    root: &FileId,
    std: &[String],
) -> Vec<cpl_items::modules::Module> {
    let l = crate::front::load(db, root);
    (l.modules.iter())
        .filter(|m| !std.contains(&m.name))
        .cloned()
        .collect()
}

/// `own_written(root)`: the record shapes, row bounds and `without` forms the program's own
/// modules write, bodies too, whether or not std writes them.
pub(crate) struct OwnWritten;
impl Query for OwnWritten {
    type Key = FileId;
    type Value = Shared<cpl_items::records::Written>;
    const NAME: &'static str = "own_written";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, root: &FileId) -> Result<Self::Value, DbError> {
        let std = db.get::<StdIndexed>(&())?.names;
        let base = db.get::<MadeRecords>(&Scope::Std)?.0;
        let own = own_modules(db, root, &std);
        let declared = cpl_items::records::variadics(&own);
        let variadics: Vec<_> = base.variadics.iter().chain(&declared).cloned().collect();
        Ok(Shared(Arc::new(cpl_items::records::written(
            &own, &variadics,
        ))))
    }
}

/// `record_ids(scope)`: each record shape `scope` writes, std's and its own, and the core's
/// struct named by its fields (`(lo:, hi:)`, items.md 2c).
pub(crate) struct RecordIdsOf;
impl Query for RecordIdsOf {
    type Key = Scope;
    type Value = Shared<cpl_items::records::RecordIds>;
    const NAME: &'static str = "record_ids";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, scope: &Self::Key) -> Result<Self::Value, DbError> {
        let mut ids = cpl_items::records::RecordIds::default();
        let lib = db.get::<StdLibAnswers>(&())?.0;
        let Some(core) = lib.facts.core else {
            return Ok(Shared(Arc::new(ids)));
        };
        let std = db.get::<StdIndexed>(&())?.names;
        let mut shapes = db.get::<MadeRecords>(&Scope::Std)?.0.shapes.clone();
        let at = match scope {
            Scope::Std => Some(core.0),
            Scope::Program(root) => {
                shapes.extend(db.get::<MadeRecords>(scope)?.0.shapes.iter().cloned());
                let l = crate::front::load(db, root);
                l.modules.iter().position(|m| m.name == std[core.0])
            }
        };
        let Some(at) = at else {
            return Ok(Shared(Arc::new(ids)));
        };
        let own = db.get::<OwnNamesOf>(&(scope.clone(), at))?.0;
        for shape in shapes {
            let name = cpl_items::records::name(&shape);
            if let Some(cpl_items::decls::Named::Struct(s)) = own.own.get(&name) {
                ids.fields.insert(*s, shape.clone());
                ids.by_fields.insert(shape, *s);
            }
        }
        Ok(Shared(Arc::new(ids)))
    }
}

/// `roles(scope)`: the fns and traits `scope`'s roles, operators and literals name: std's,
/// then each of its own items' claims.
pub(crate) struct RolesOf;
impl Query for RolesOf {
    type Key = Scope;
    type Value = Shared<cpl_items::sig::RoleTable>;
    const NAME: &'static str = "roles";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, scope: &Self::Key) -> Result<Self::Value, DbError> {
        let lib = db.get::<StdLibAnswers>(&())?.0;
        if let Scope::Std = scope {
            let mut table = cpl_items::sig::RoleTable::of_facts(&lib.facts);
            for item in &lib.items {
                let sig = db.get::<SignatureOf>(&(Scope::Std, item.clone()))?.0;
                for (f, _, facts) in &sig.fns {
                    table.op_fns.extend(facts.ops.iter().map(|o| (*o, *f)));
                }
            }
            return Ok(Shared(Arc::new(table)));
        }
        let mut table = Arc::unwrap_or_clone(db.get::<RolesOf>(&Scope::Std)?.0);
        for item in &own_items(db, scope)? {
            let sig = db.get::<SignatureOf>(&(scope.clone(), item.clone()))?.0;
            for (f, _, facts) in &sig.fns {
                table.add_fn(*f, facts);
            }
            for (t, _, facts) in &sig.traits {
                table.add_trait(*t, facts);
            }
        }
        Ok(Shared(Arc::new(table)))
    }
}

/// `marks(scope)`: the searches its fns' marks serve, folded from its items' signatures: std's
/// fns in row order, then the scope's own in load order.
pub(crate) struct MarksOf;
impl Query for MarksOf {
    type Key = Scope;
    type Value = Shared<cpl_items::decls::MarkIndex>;
    const NAME: &'static str = "marks";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, scope: &Scope) -> Result<Self::Value, DbError> {
        let lib = db.get::<StdLibAnswers>(&())?.0;
        let (mut marks, items) = match scope {
            Scope::Std => (Default::default(), lib.items.clone()),
            Scope::Program(_) => {
                let std = db.get::<MarksOf>(&Scope::Std)?.0;
                (Arc::unwrap_or_clone(std), own_items(db, scope)?)
            }
        };
        let sigs = signatures(db, scope, items)?;
        for (f, fd, x) in fns_in_rows(&sigs, scope, &lib.facts.order.fns) {
            marks.add(*f, fd, x);
        }
        Ok(Shared(Arc::new(marks)))
    }
}

/// The signatures of a scope's own `items`, in the order given.
fn signatures<Q: Query>(
    db: &Computing<Q>,
    scope: &Scope,
    items: Vec<ItemId>,
) -> Result<Vec<Arc<Signature>>, DbError> {
    let mut sigs = Vec::new();
    for item in items {
        sigs.push(db.get::<SignatureOf>(&(scope.clone(), item))?.0);
    }
    Ok(sigs)
}

/// The fns of `sigs` in row order: std's by its fact order, a program's as its items list them.
fn fns_in_rows<'a>(
    sigs: &'a [Arc<Signature>],
    scope: &Scope,
    std_order: &[cpl_ty::ty::FnId],
) -> Vec<&'a (
    cpl_ty::ty::FnId,
    cpl_items::decls::FnDecl,
    cpl_items::decls::FnFacts,
)> {
    let mut fns: Vec<_> = sigs.iter().flat_map(|s| &s.fns).collect();
    if let Scope::Std = scope {
        let rows: BTreeMap<_, _> = (std_order.iter().enumerate())
            .map(|(i, f)| (*f, i))
            .collect();
        fns.sort_by_key(|(f, ..)| rows.get(f).copied());
    }
    fns
}

/// `methods(scope)`: the library methods, method-declaring traits and renamed fns a member name
/// finds, std's layer then the program's own items.
pub(crate) struct MethodsOf;
impl Query for MethodsOf {
    type Key = Scope;
    type Value = Shared<cpl_items::decls::MethodIndex>;
    const NAME: &'static str = "methods";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, scope: &Scope) -> Result<Self::Value, DbError> {
        let lib = db.get::<StdLibAnswers>(&())?.0;
        let (mut index, items) = match scope {
            Scope::Std => (Default::default(), lib.items.clone()),
            Scope::Program(_) => {
                let std = db.get::<MethodsOf>(&Scope::Std)?.0;
                (Arc::unwrap_or_clone(std), own_items(db, scope)?)
            }
        };
        let sigs = signatures(db, scope, items)?;
        for (f, fd, x) in fns_in_rows(&sigs, scope, &lib.facts.order.fns) {
            index.add_fn(*f, fd, x);
        }
        let mut traits: Vec<_> = sigs.iter().flat_map(|s| &s.traits).collect();
        if let Scope::Std = scope {
            let order = &lib.facts.order.traits;
            let rows: BTreeMap<_, _> = (order.iter().enumerate()).map(|(i, t)| (*t, i)).collect();
            traits.sort_by_key(|(t, ..)| rows.get(t).copied());
        }
        for (tr, td, _) in traits {
            index.add_trait(*tr, td);
        }
        Ok(Shared(Arc::new(index)))
    }
}

/// `struct_claims(scope)`: the structs `scope`'s roles, tuples and `@member` names claim: std's
/// from the modules the scope loads, then each of its own modules' in load order.
pub(crate) struct StructClaimsOf;
impl Query for StructClaimsOf {
    type Key = Scope;
    type Value = Shared<cpl_items::sig::StructClaims>;
    const NAME: &'static str = "struct_claims";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, scope: &Self::Key) -> Result<Self::Value, DbError> {
        let lib = db.get::<StdLibAnswers>(&())?.0;
        let mut claims = cpl_items::sig::StructClaims::of_facts(&lib.facts);
        let Scope::Program(root) = scope else {
            return Ok(Shared(Arc::new(claims)));
        };
        let l = crate::front::load(db, root);
        let owners = db.get::<RowOwnersOf>(&Scope::Std)?.0;
        let seen = |s: cpl_ty::ty::StructId| {
            let Some(item) = owners.of_struct(s) else {
                return true;
            };
            let at = l.modules.iter().position(|m| *m.name == *item.module);
            at.is_none_or(|k| l.seen.get(k).copied().unwrap_or(true))
        };
        claims.retain(seen);
        let std = db.get::<StdIndexed>(&())?.names;
        let salt = db.input::<crate::front::StdKeysSalt>(&())?.unwrap_or(0);
        for module in l.modules.iter().filter(|m| !std.contains(&m.name)) {
            let read = cpl_items::decls::read::read_module(module);
            for (s, c) in cpl_items::sig::struct_claims(&read, salt) {
                claims.add(s, c);
            }
        }
        Ok(Shared(Arc::new(claims)))
    }
}

/// `scope((scope, m))`: what each name means in module `m`, what it exports and what its `use`
/// lines get wrong, from the own names of the modules it sees (items.md 2a).
pub(crate) struct ScopeOf;
impl Query for ScopeOf {
    type Key = (Scope, usize);
    type Value = Shared<scope::Scope>;
    const NAME: &'static str = "scope";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, (sc, m): &Self::Key) -> Result<Self::Value, DbError> {
        let lib = db.get::<StdLibAnswers>(&())?.0;
        let std = db.get::<StdIndexed>(&())?.names;
        let (names, within, prelude, core, program) = match sc {
            Scope::Std => {
                let within = (0..lib.modules)
                    .map(|k| Ok(db.get::<StdModuleAnswer>(&k)?.0.within))
                    .collect::<Result<Vec<_>, DbError>>()?;
                (std.to_vec(), within, BTreeMap::new(), lib.facts.core, false)
            }
            Scope::Program(root) => {
                let l = crate::front::load(db, root);
                // A std module sees what it sees under std, so its answers are std's; only the
                // core is seen again, over the records the program writes (items.md 2c).
                let name = &l.modules[*m].name;
                if let Some(k) = std.iter().position(|n| n == name) {
                    if lib.facts.core != Some(ModId(k)) {
                        return db.get::<ScopeOf>(&(Scope::Std, k));
                    }
                }
                let index = |m: &str| l.modules.iter().position(|x| x.name == m).map(ModId);
                let names = (l.modules.iter().zip(&l.seen))
                    .map(|(x, seen)| if *seen { x.name.clone() } else { String::new() })
                    .collect();
                let within: Vec<Option<ModId>> = (l.modules.iter())
                    .map(|x| x.within.as_deref().and_then(index))
                    .collect();
                let core = (lib.facts.core).and_then(|c| index(&std[c.0]));
                let last = ModId(l.modules.len() - 1);
                let mut at = Some(ModId(*m));
                while at.is_some_and(|a| a != last) {
                    at = at.and_then(|a| within[a.0]);
                }
                let prelude = l.prelude.clone().into_iter().collect();
                (names, within, prelude, core, at == Some(last))
            }
        };
        let own = (0..names.len())
            .map(|k| Ok(db.get::<OwnNamesOf>(&(sc.clone(), k))?.0))
            .collect::<Result<Vec<_>, DbError>>()?;
        let ms = scope::Modules {
            names: &names,
            own: &own,
            within: &within,
            prelude: &prelude,
            core,
        };
        Ok(Shared(Arc::new(scope::scope(&ms, *m, program))))
    }
}

/// `struct_sets((scope, s))`: how many set parameters struct `s` takes, from its fields' types,
/// a struct holding another taking that one's too: the least fixpoint over the structs that
/// hold each other (items.md 7a (l) 2b). A std struct's is std's own answer.
pub(crate) struct StructSetsOf;
impl Query for StructSetsOf {
    type Key = (Scope, cpl_ty::ty::StructId);
    type Value = usize;
    const NAME: &'static str = "struct_sets";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, (scope, s): &Self::Key) -> Result<usize, DbError> {
        let std_owner = db.get::<RowOwnersOf>(&Scope::Std)?.0;
        if let Some(item) = std_owner.of_struct(*s) {
            let sig = db.get::<SignatureOf>(&(Scope::Std, item.clone()))?.0;
            let row = sig.structs.iter().find(|(x, _, _)| x == s);
            return Ok(row.map_or(0, |(_, r, _)| r.n_sets));
        }
        let Some(p) = program_struct(db, scope, *s)? else {
            return Ok(0);
        };
        p.with(db, scope, |item, sd, view, items, doms| {
            cpl_items::decls::sets_of(item, sd, view, items, items, doms)
        })
    }
    fn bottom(_: &Self::Key) -> Option<usize> {
        Some(0)
    }
}

/// A program struct: its module, its item and its form.
struct ProgramStruct {
    module: usize,
    last: bool,
    item: ItemId,
    form: cpl_items::sig::StructForm,
}

/// Program struct `s`, when one of the program's own modules declares it.
fn program_struct(
    db: &Db,
    scope: &Scope,
    s: cpl_ty::ty::StructId,
) -> Result<Option<ProgramStruct>, DbError> {
    let Scope::Program(root) = scope else {
        return Ok(None);
    };
    let l = crate::front::load(db, root);
    let std = db.get::<StdIndexed>(&())?.names;
    let salt = db.input::<crate::front::StdKeysSalt>(&())?.unwrap_or(0);
    for (m, module) in l.modules.iter().enumerate() {
        if std.contains(&module.name) {
            continue;
        }
        let read = cpl_items::decls::read::read_module(module);
        let (_, forms) = cpl_items::sig::struct_forms(&read, salt);
        if let Some((_, item, form)) = forms.into_iter().find(|(x, _, _)| *x == s) {
            let last = m + 1 == l.modules.len();
            return Ok(Some(ProgramStruct {
                module: m,
                last,
                item,
                form,
            }));
        }
    }
    Ok(None)
}

impl ProgramStruct {
    /// `f` of the struct, its module's view, the tables and the domains its types may name.
    fn with<T>(
        &self,
        db: &Db,
        scope: &Scope,
        f: impl FnOnce(
            &ItemId,
            &cpl_items::sig::StructForm,
            &cpl_items::decls::View,
            &crate::db_items::DbItems,
            cpl_items::decls::Doms,
        ) -> T,
    ) -> Result<T, DbError> {
        let view = db
            .get::<ScopeOf>(&(scope.clone(), self.module))?
            .0
            .view
            .clone();
        let items = crate::db_items::DbItems::new(db, scope);
        let none = Default::default();
        let doms = cpl_items::decls::Doms {
            own: &none,
            top: self
                .last
                .then_some(&items as &dyn cpl_items::views::DomFacts),
        };
        Ok(f(&self.item, &self.form, &view, &items, doms))
    }
}

/// `struct_defaults((scope, s))`: struct `s`'s default type arguments, or none when it declares
/// none. A std struct's are std's own answer.
pub(crate) struct StructDefaultsOf;
impl Query for StructDefaultsOf {
    type Key = (Scope, cpl_ty::ty::StructId);
    type Value = Shared<Option<Vec<Option<cpl_ty::ty::Ty>>>>;
    const NAME: &'static str = "struct_defaults";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, (scope, s): &Self::Key) -> Result<Self::Value, DbError> {
        let std_owner = db.get::<RowOwnersOf>(&Scope::Std)?.0;
        if let Some(item) = std_owner.of_struct(*s) {
            let sig = db.get::<SignatureOf>(&(Scope::Std, item.clone()))?.0;
            let row = sig.structs.iter().find(|(x, _, _)| x == s);
            return Ok(Shared(Arc::new(
                row.and_then(|(_, _, f)| f.defaults.clone()),
            )));
        }
        let Some(p) = program_struct(db, scope, *s)? else {
            return Ok(Shared(Arc::new(None)));
        };
        let got = p.with(db, scope, |item, sd, view, items, doms| {
            cpl_items::decls::defaults_of(item, sd, view, items, items, doms)
        })?;
        Ok(Shared(Arc::new(got.map(|(tys, _)| tys))))
    }
}

/// `struct_head((scope, s))`: what struct `s`'s uses read before its fields are converted:
/// its parameters, owned domains, variants and field names (items.md 7a (l) 2a). A program
/// module's struct's is read from its item's syntax; std's, and a record's, from its row.
pub(crate) struct StructHeadOf;
impl Query for StructHeadOf {
    type Key = (Scope, cpl_ty::ty::StructId);
    type Value = Shared<Option<cpl_items::sig::StructHead>>;
    const NAME: &'static str = "struct_head";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, (scope, s): &Self::Key) -> Result<Self::Value, DbError> {
        let row = |scope: &Scope, item: &ItemId| -> Result<_, DbError> {
            let sig = db.get::<SignatureOf>(&(scope.clone(), item.clone()))?.0;
            let row = sig.structs.iter().find(|(x, _, _)| x == s);
            Ok(Shared(Arc::new(row.map(|(_, r, x)| {
                cpl_items::sig::StructHead::of_row(r, x.arity.clone())
            }))))
        };
        if let Some(item) = db.get::<RowOwnersOf>(&Scope::Std)?.0.of_struct(*s) {
            return row(&Scope::Std, item);
        }
        if let Scope::Program(root) = scope {
            let l = crate::front::load(db, root);
            let std = db.get::<StdIndexed>(&())?.names;
            let salt = db.input::<crate::front::StdKeysSalt>(&())?.unwrap_or(0);
            for module in l.modules.iter().filter(|m| !std.contains(&m.name)) {
                let read = cpl_items::decls::read::read_module(module);
                let heads = cpl_items::sig::struct_heads(&read, salt);
                if let Some((_, h)) = heads.into_iter().find(|(x, _)| x == s) {
                    return Ok(Shared(Arc::new(Some(h))));
                }
            }
        }
        match db.get::<RowOwnersOf>(scope)?.0.of_struct(*s) {
            Some(item) => row(scope, item),
            None => Ok(Shared(Arc::new(None))),
        }
    }
}

/// A name a check asks which std modules export.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Exported(pub(crate) cpl_items::sym::Sym);

impl cpl_base::show::Show for Exported {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.field("name", cpl_base::log::Val::Text(format!("{:?}", self.0)));
    }
}

/// `exporters(name)`: the std modules but core that export `name` publicly, from their module
/// answers: an `import` hint for an unknown name, the same under every scope.
pub(crate) struct Exporters;
impl Query for Exporters {
    type Key = Exported;
    type Value = ExportingMods;
    const NAME: &'static str = "exporters";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, name: &Exported) -> Result<ExportingMods, DbError> {
        let lib = db.get::<StdLibAnswers>(&())?.0;
        let mut out = Vec::new();
        for m in (0..lib.modules)
            .map(cpl_items::decls::ModId)
            .filter(|m| Some(*m) != lib.facts.core)
        {
            let a = db.get::<StdModuleAnswer>(&m.0)?.0;
            if a.exports.get(&name.0).is_some_and(|e| e.1) {
                out.push(m);
            }
        }
        Ok(ExportingMods(out))
    }
}

/// The std modules that export a name.
#[derive(Clone, PartialEq, Eq, Default)]
pub(crate) struct ExportingMods(pub(crate) Vec<cpl_items::decls::ModId>);

impl cpl_base::show::Show for ExportingMods {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("modules", self.0.len());
    }
}
