use crate::front::StdComponents;
use cpl_items::decls::*;

#[test]
fn std_made_by_groups_is_std_made_whole() {
    let db = crate::tests::warm();
    let (mods, reads, records) = crate::front::std_reads(&db).unwrap();
    let groups = db.get::<StdComponents>(&()).unwrap();
    let whole = cpl_items::decls::read::prepare_read(&mods, &reads, &records, 0);
    let made = cpl_items::decls::prepare_by_groups(&crate::front::DbStd(&db)).unwrap();
    assert!(groups.len() > 1);
    // What each declares, apart from the row it was built at.
    let impls = |d: &Decls| -> Vec<String> {
        let mut v: Vec<String> = (d.impls.iter())
            .map(|im| {
                let tr = d.traits.key(im.trait_.tr);
                format!("{tr:?} {:?} {:?} {:?}", im.trait_.args, im.for_, im.module)
            })
            .collect();
        v.sort();
        v
    };
    let items = |ks: Vec<String>| {
        let mut ks = ks;
        ks.sort();
        ks
    };
    let fns = |d: &Decls| items(d.fns.keys().map(|k| format!("{:?}", k.item)).collect());
    let structs = |d: &Decls| items(d.structs.keys().map(|k| format!("{k:?}")).collect());
    let traits = |d: &Decls| items(d.traits.keys().map(|k| format!("{k:?}")).collect());
    let errors = |d: &Decls| {
        let e = &d.item_errors;
        let all = (e
            .fns
            .values()
            .chain(e.structs.values())
            .chain(e.traits.values()))
        .flatten();
        items(
            (all.chain(d.module_errors.iter().flatten()).chain(&d.errors))
                .map(|m| format!("{m:?}"))
                .collect(),
        )
    };
    let (a, b) = (&whole.d, &made.d);
    assert_eq!(impls(a), impls(b));
    assert_eq!(fns(a), fns(b));
    assert_eq!(structs(a), structs(b));
    assert_eq!(traits(a), traits(b));
    // Groups merge roles by first claim (`merged_roles`); built whole, a second claim is
    // `again`'s error, so a role two groups claim fails here.
    assert_eq!(errors(a), errors(b));
    assert_eq!(errors(a), Vec::<String>::new());
    assert_eq!((&whole.shapes, &whole.rows), (&made.shapes, &made.rows));
}

/// A module's edges are the names it reads: one that reads no `use` of `std.rand` is in no
/// group after it, and std_derived still gives its structs their `Random` impls.
#[test]
fn a_module_naming_no_trait_gets_no_edge_to_it() {
    let db = crate::tests::warm();
    let (mods, _, _) = crate::front::std_reads(&db).unwrap();
    let groups = db.get::<StdComponents>(&()).unwrap();
    let std = db.get::<crate::front::StdIndexed>(&()).unwrap();
    let rand = std.names.iter().position(|n| n == "std.rand").unwrap();
    let mut sees: Vec<Vec<bool>> = Vec::new();
    let mut blind = Vec::new();
    for g in groups.iter() {
        let mut seen = vec![false; mods.len()];
        for &m in &g.modules {
            seen[m] = true;
        }
        for &i in &g.imports {
            for (s, &by) in seen.iter_mut().zip(&sees[i]) {
                *s |= by;
            }
        }
        if !seen[rand] {
            blind.extend(g.modules.iter().copied());
        }
        sees.push(seen);
    }
    assert!(!blind.is_empty());
    for &m in &blind {
        let crate::front::StdUses(uses) =
            db.get::<crate::front::StdImports>(&std.names[m]).unwrap();
        assert!(
            uses.iter().all(|(u, _)| u != "std.rand"),
            "{}",
            std.names[m]
        );
    }
    let made = cpl_items::decls::prepare_by_groups(&crate::front::DbStd(&db)).unwrap();
    let d = &made.d;
    assert!((d.impls.iter()).any(|im| {
        d.traits[im.trait_.tr].name == "Random" && im.derived && blind.contains(&im.module.0)
    }));
}

/// `use std.rand.Rng` names `std.rand` as `use std.rand.{Rng}` does: std.lazy's group reads it.
#[test]
fn an_item_path_use_reads_its_module() {
    let db = crate::tests::warm();
    let groups = db.get::<StdComponents>(&()).unwrap();
    let std = db.get::<crate::front::StdIndexed>(&()).unwrap();
    let group = |n: &str| {
        let m = std.names.iter().position(|x| x == n).unwrap();
        groups.iter().position(|g| g.modules.contains(&m)).unwrap()
    };
    let (lazy, rand) = (group("std.lazy"), group("std.rand"));
    assert!(lazy == rand || cpl_items::decls::under(&groups, lazy).contains(&rand));
}

/// A derive whose fields' impls only std_derived makes waits for it: JumpTree's `Random` needs
/// `Option`'s, which no group of std.tree's makes.
#[test]
fn a_derive_waiting_on_std_derived_is_made_after_the_merge() {
    let db = crate::tests::warm();
    let made = cpl_items::decls::prepare_by_groups(&crate::front::DbStd(&db)).unwrap();
    let d = &made.d;
    assert!(d.impls.iter().any(|im| {
        d.traits[im.trait_.tr].name == "Random"
            && im.derived
            && matches!(&im.for_, cpl_ty::ty::Ty::Struct(s, ..)
                if &*d.structs.key(*s).item.name == "JumpTree")
    }));
}

/// Std's items read back from their text alone are the items its files' parse holds
/// (`syntax.item-parse-equal`, std half): what a loaded library's items rely on.
#[test]
fn every_std_item_parses_alone_as_in_its_file() {
    let mut n = 0;
    for (path, text) in cpl_std::TEXTS {
        let file = cpl_syntax::parse(text);
        for item in file.items() {
            let alone = cpl_syntax::parse_item(&item.text());
            assert_eq!(
                alone.as_ref(),
                Some(item.green()),
                "{path}: {}",
                item.text()
            );
            n += 1;
        }
    }
    assert!(n > 1000, "{n} std items");
}

/// Every row std declares reads back equal from its artifact encoding (items.md A3).
#[test]
fn every_std_row_reads_back_as_written() {
    fn trip<T>(rows: impl Iterator<Item = T>) -> usize
    where
        T: cpl_persist::Encode + cpl_persist::Decode + Clone + PartialEq + 'static,
    {
        let mut n = 0;
        for row in rows {
            let bytes = cpl_persist::single(row.clone()).expect("encodes");
            assert!(cpl_persist::read_single::<T>(&bytes).expect("decodes") == Some(row));
            n += 1;
        }
        n
    }
    let db = crate::tests::warm();
    let (mods, reads, records) = crate::front::std_reads(&db).unwrap();
    let whole = cpl_items::decls::read::prepare_read(&mods, &reads, &records, 0);
    let d = &whole.d;
    assert!(trip(d.fns.iter().cloned()) > 1000);
    assert!(trip(d.structs.iter().cloned()) > 100);
    assert!(trip(d.traits.iter().cloned()) > 10);
    assert!(trip(d.impls.iter().cloned()) > 100);
    trip(d.consts.iter().cloned());
    trip(d.contexts.iter().cloned());
    trip(d.aliases.iter().cloned());
    trip(d.top_ranges.iter().cloned());
    trip(d.top_values.iter().cloned());
    assert_eq!(trip(std::iter::once(d.syntax.clone())), 1);
}

/// Every std item's signature reads back as written, and together they hold every row.
#[test]
fn every_std_signature_reads_back_as_written() {
    let db = crate::tests::warm();
    let (mods, reads, records) = crate::front::std_reads(&db).unwrap();
    let whole = cpl_items::decls::read::prepare_read(&mods, &reads, &records, 0);
    let d = &whole.d;
    let rows = cpl_items::decls::ItemRows::of(d);
    let (mut fns, mut structs, mut impls, mut names) = (0, 0, 0, 0);
    for item in rows.items() {
        let sig = rows.signature(d, item);
        (fns, structs, impls) = (
            fns + sig.fns.len(),
            structs + sig.structs.len(),
            impls + sig.impls.len(),
        );
        names += sig.type_names.len() + sig.use_names.len() + sig.decorator_names.len();
        let bytes = cpl_persist::single(sig.clone()).expect("encodes");
        assert!(
            cpl_persist::read_single(&bytes).expect("decodes") == Some(sig),
            "{item:?}"
        );
    }
    assert_eq!(
        (fns, structs, impls),
        (d.fns.len(), d.structs.len(), d.impls.len())
    );
    let all = d.item_type_names.len() + d.use_names.len() + d.decorator_names.len();
    assert_eq!(names, all);
    assert!(all > 100);
}

/// Every std module's answer reads back as written.
#[test]
fn every_std_module_answer_reads_back_as_written() {
    let db = crate::tests::warm();
    let (mods, reads, records) = crate::front::std_reads(&db).unwrap();
    let whole = cpl_items::decls::read::prepare_read(&mods, &reads, &records, 0);
    let d = &whole.d;
    assert!(d.module_names.len() > 30);
    for m in 0..d.module_names.len() {
        let answer = ModuleAnswer::of(d, ModId(m));
        let bytes = cpl_persist::single(answer.clone()).expect("encodes");
        assert!(
            cpl_persist::read_single(&bytes).expect("decodes") == Some(answer),
            "{m}"
        );
    }
}

/// Std's library facts read back as written.
#[test]
fn std_facts_read_back_as_written() {
    let db = crate::tests::warm();
    let (mods, reads, records) = crate::front::std_reads(&db).unwrap();
    let whole = cpl_items::decls::read::prepare_read(&mods, &reads, &records, 0);
    let facts = LibFacts::of(&whole.d);
    assert!(facts.names.len() > 1000);
    let bytes = cpl_persist::single(facts.clone()).expect("encodes");
    assert!(cpl_persist::read_single(&bytes).expect("decodes") == Some(facts));
}

/// Std's declarations made again from its items' signatures, its modules' answers and its
/// facts equal the ones built from its source (items.md A3 (d)).
#[test]
fn std_rebuilt_from_its_answers_is_std() {
    use cpl_items::decls::{Answers, Decls, ItemRows};
    let db = crate::tests::warm();
    let (mods, reads, records) = crate::front::std_reads(&db).unwrap();
    let whole = cpl_items::decls::read::prepare_read(&mods, &reads, &records, 0);
    let d = &whole.d;
    let rows = ItemRows::of(d);
    let items: Vec<_> = (rows.items())
        .map(|i| (i.clone(), std::sync::Arc::new(rows.signature(d, i))))
        .collect();
    let modules: Vec<_> = (0..d.module_names.len())
        .map(|m| ModuleAnswer::of(d, ModId(m)))
        .collect();
    let facts = LibFacts::of(d);
    let r = Decls::rebuilt(Answers {
        syntax: d.syntax.clone(),
        items: &items,
        modules: &modules,
        facts: &facts,
    })
    .expect("rebuilds");
    let differ = decls_differ(&r, d);
    assert!(differ.is_empty(), "{differ:?}");
    assert!(r == *d);
    // A row no item declares, or one two items declare, is refused, never guessed at.
    let at = (items.iter().position(|(_, s)| !s.fns.is_empty())).expect("std has fns");
    let mut short = items.clone();
    short.remove(at);
    let mut twice = items.clone();
    twice.push(items[at].clone());
    for bad in [short, twice] {
        let a = Answers {
            syntax: d.syntax.clone(),
            items: &bad,
            modules: &modules,
            facts: &facts,
        };
        assert!(Decls::rebuilt(a).is_err());
    }
}

/// Std's layer made again from its answers, each written and read back first, is std's
/// (items.md A3 (e)): what `Db::preload` will load.
#[test]
fn std_loaded_from_its_written_answers_is_std() {
    use cpl_items::decls::{Answers, ItemRows, LayerFacts, Prepared};
    fn trip<T: cpl_persist::Encode + cpl_persist::Decode + Clone + 'static>(x: &T) -> T {
        let bytes = cpl_persist::single(x.clone()).expect("encodes");
        cpl_persist::read_single(&bytes)
            .expect("decodes")
            .expect("holds it")
    }
    let db = crate::tests::warm();
    let (mods, reads, records) = crate::front::std_reads(&db).unwrap();
    let whole = cpl_items::decls::read::prepare_read(&mods, &reads, &records, 0);
    let d = &whole.d;
    let rows = ItemRows::of(d);
    let items: Vec<_> = (rows.items())
        .map(|i| (i.clone(), std::sync::Arc::new(trip(&rows.signature(d, i)))))
        .collect();
    let modules: Vec<_> = (0..d.module_names.len())
        .map(|m| trip(&ModuleAnswer::of(d, ModId(m))))
        .collect();
    let facts = trip(&LibFacts::of(d));
    let layer = trip(&LayerFacts::of(&whole, &mods));
    let answers = Answers {
        syntax: trip(&d.syntax),
        items: &items,
        modules: &modules,
        facts: &facts,
    };
    let loaded = Prepared::rebuilt(answers, &layer).expect("rebuilds");
    assert!(loaded.d == *d);
    assert!(loaded == whole);
}

/// A database that preloads std's answers, exported from one that computed them, makes std's
/// declarations from them alone, reading none of std's source (items.md A3 (f)).
/// A database with std's texts set, and its revision before anything is loaded into it.
fn fresh_std() -> cpl_db::db::Db {
    let db = cpl_db::db::Db::default();
    crate::front::set_std(&db, &crate::front::host::std_texts(None)).unwrap();
    db
}

#[test]
fn std_loaded_from_its_artifact_reads_no_std_source() {
    use crate::front::{preload_std, std_artifact, StdCollected, StdDecls, StdImports};
    use crate::front::{StdIndexed, StdParsed, StdRead, StdTexted};
    use cpl_db::db::Query as _;
    let lib = crate::tests::derived();
    let made = lib.get::<StdDecls>(&()).unwrap();
    let bytes = std_artifact(&lib, 7).unwrap();
    assert_eq!(
        std_artifact(&lib, 7).unwrap(),
        bytes,
        "the bytes depend only on the answers"
    );
    let db = fresh_std();
    let answers = lib.get::<crate::front::StdLibAnswers>(&()).unwrap().0;
    let names = lib.get::<StdIndexed>(&()).unwrap().names;
    assert_eq!(
        preload_std(&db, 7, &bytes),
        Ok(13 + answers.items.len() + 2 * answers.modules + 2 * names.len())
    );
    {
        use crate::front::answers::{
            ImplsOf, MarksOf, MethodsOf, RecordIdsOf, RolesOf, RowOwnersOf, StructClaimsOf,
        };
        let std = crate::front::queries::Scope::Std;
        let same = |a: bool, what: &str| assert!(a, "std's {what} load as made");
        same(
            db.get::<RowOwnersOf>(&std) == lib.get::<RowOwnersOf>(&std),
            "row owners",
        );
        same(
            db.get::<StructClaimsOf>(&std) == lib.get::<StructClaimsOf>(&std),
            "claims",
        );
        same(db.get::<RolesOf>(&std) == lib.get::<RolesOf>(&std), "roles");
        same(db.get::<MarksOf>(&std) == lib.get::<MarksOf>(&std), "marks");
        same(
            db.get::<MethodsOf>(&std) == lib.get::<MethodsOf>(&std),
            "methods",
        );
        same(db.get::<ImplsOf>(&std) == lib.get::<ImplsOf>(&std), "impls");
        same(
            db.get::<RecordIdsOf>(&std) == lib.get::<RecordIdsOf>(&std),
            "record ids",
        );
        same(
            db.get::<crate::db_items::DeclTablesOf>(&std)
                == lib.get::<crate::db_items::DeclTablesOf>(&std),
            "decl tables",
        );
    }
    for m in 0..answers.modules {
        let own = |db: &cpl_db::db::Db| db.get::<crate::front::StdOwnNames>(&m).unwrap();
        assert!(own(&db) == own(&lib), "module {m}'s own names load as made");
    }
    assert!(db.get::<StdDecls>(&()).unwrap().0 == made.0);
    assert!(db.get::<StdIndexed>(&()).unwrap() == lib.get::<StdIndexed>(&()).unwrap());
    for n in names.iter() {
        assert!(db.get::<StdImports>(n).unwrap() == lib.get::<StdImports>(n).unwrap());
        assert!(db.get::<StdTexted>(n).unwrap() == lib.get::<StdTexted>(n).unwrap());
    }
    // A program's check takes std's modules from its answers, parsing none whole.
    let root = super::program(&db, "print(1)\n", &super::Roots::std());
    let (_, diags) = crate::units(&db, &root, None, cpl_base::build::Checks::CHECKED);
    assert!(diags.is_empty(), "{diags:?}");
    let computed = db.computed();
    for q in [
        StdCollected::NAME,
        StdParsed::NAME,
        StdRead::NAME,
        StdDecls::NAME,
        StdIndexed::NAME,
        StdImports::NAME,
        StdTexted::NAME,
    ] {
        assert_eq!(computed.get(q), None, "{q}");
    }
    let hashed = computed.get(crate::front::SourceHashed::NAME);
    assert_eq!(hashed, Some(&names.len()), "each std text is hashed once");
}

/// Std's own row and module reads are its answers: loaded from the artifact, they collect no
/// std declarations.
#[test]
fn std_reads_from_its_artifact_collect_nothing() {
    use crate::db_items::read::{DeclRead, Read};
    use crate::db_items::DbItems;
    use crate::front::queries::{Scope, StdDeclared};
    use crate::front::{preload_std, std_artifact, StdCollected, StdDecls};
    use cpl_db::db::Query as _;
    let lib = crate::tests::warm();
    let made = lib.get::<StdDecls>(&()).unwrap();
    let db = fresh_std();
    assert!(preload_std(&db, 7, &std_artifact(&lib, 7).unwrap()).is_ok());
    let f = made.0.d.fns.ids().next().unwrap();
    let m = cpl_items::decls::ModId(0);
    let named = <cpl_items::decls::Decls as cpl_items::views::Names>::names(&made.0.d, m)[0].0;
    for r in [
        Read::ItemsF(f),
        Read::FnFactsRefused(f),
        Read::ItemErrorsModuleErrors(m),
    ] {
        let got = db.get::<DeclRead>(&(Scope::Std, r.clone())).unwrap();
        let want = lib.get::<DeclRead>(&(Scope::Std, r.clone())).unwrap();
        assert!(got == want, "{}", r.name());
    }
    {
        use cpl_items::views::Names;
        let (x, w) = (
            DbItems::new(&db, &Scope::Std),
            DbItems::new(&lib, &Scope::Std),
        );
        assert!(x.names(m) == w.names(m), "names");
        assert!(x.named(m, named) == w.named(m, named), "named");
        assert!(x.export(m, named) == w.export(m, named), "export");
        assert!(
            x.is_ambiguous(m, named) == w.is_ambiguous(m, named),
            "is_ambiguous"
        );
    }
    let computed = db.computed();
    for q in [StdDeclared::NAME, StdCollected::NAME] {
        assert_eq!(computed.get(q), None, "{q}");
    }
}

#[test]
fn std_artifact_refused_holds_nothing() {
    use crate::front::{preload_std, std_artifact, StdDecls, StdKeysSalt, Unloaded};
    let bytes = std_artifact(&crate::tests::derived(), 7).unwrap();
    let refused = |db: &cpl_db::db::Db, build: u64, bytes: &[u8]| {
        let got = preload_std(db, build, bytes);
        assert!(got.is_err(), "{got:?}");
        for q in [
            "std_lib_answers",
            "std_signature",
            "std_module_answer",
            "std_decls",
            "std_index",
            "std_imports",
        ] {
            assert_eq!(db.rows(q).map_or(0, |r| r.len()), 0, "{got:?} held {q}");
        }
        got.unwrap_err()
    };
    let db = fresh_std();
    assert!(matches!(refused(&db, 8, &bytes), Unloaded::Bad(_)));
    let mut flipped = bytes.clone();
    let mid = flipped.len() / 2;
    flipped[mid] ^= 1;
    assert!(matches!(refused(&db, 7, &flipped), Unloaded::Bad(_)));
    assert!(matches!(
        refused(&db, 7, &bytes[..bytes.len() - 1]),
        Unloaded::Bad(_)
    ));
    db.set_durable::<StdKeysSalt>((), 1).unwrap();
    assert!(matches!(refused(&db, 7, &bytes), Unloaded::Stale(_)));
    db.set_durable::<StdKeysSalt>((), 0).unwrap();
    assert!(preload_std(&db, 7, &bytes).is_ok());
    // Std made from its source after a refusal is std.
    let other = fresh_std();
    let _ = preload_std(&other, 8, &bytes);
    assert!(other.get::<StdDecls>(&()).unwrap().0 == db.get::<StdDecls>(&()).unwrap().0);
}

/// The `Decls` fields on which `r` and `d` differ.
pub(super) fn decls_differ(
    r: &cpl_items::decls::Decls,
    d: &cpl_items::decls::Decls,
) -> Vec<&'static str> {
    let mut differ = Vec::new();
    macro_rules! same {
        ($($f:ident),*) => {$(
            if r.$f != d.$f {
                differ.push(stringify!($f));
            }
        )*};
    }
    same!(
        syntax,
        fns,
        item_fns,
        structs,
        traits,
        impls,
        item_type_names,
        use_names,
        decorator_names,
        views,
        ambiguous,
        module_names,
        of_std,
        within,
        exports,
        program,
        core,
        statements,
        module_errors,
        item_errors,
        refused,
        consts,
        contexts,
        struct_sets,
        struct_defaults,
        struct_arity,
        tuples,
        member_types,
        sugar,
        roles,
        records,
        aliases,
        errors,
        misdeclared,
        absent,
        rejected_bodies,
        refused_fns,
        methods,
        overloads,
        place_pairs,
        top_doms,
        top_types,
        fresh_doms,
        dom_keys,
        dom_rows_made,
        dom_random,
        top_ranges,
        ranges_after,
        enum_rows,
        fresh_slots,
        ret_holes,
        top_values,
        operators,
        operator_methods,
        literals,
        domain_params,
        ordered_params,
        coercions,
        view_fns,
        memo_homes,
        role_members,
        memo_clears,
        from_op,
        op_fns,
        pattern_fns,
        input_fns,
        test_fns,
        interactor_fns,
        index_fns,
        marks_by,
        top_dom_names,
        free_forms,
        seen,
        unseen_records,
        impls_by_trait,
        impls_by_member,
        impls_by_head,
        impls_unheaded,
        impls_by_trait_head,
        syms,
        core_types,
        impls_ranked
    );
    differ
}
