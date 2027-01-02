//! `decls(root)` answers by what the declarations say, not by which parse made them: a body
//! edit leaves the answer equal, so its readers keep theirs, and a signature edit changes it.
use crate::front::items::Source;
use crate::front::set_std;
use crate::linked::Declared;
use cpl_base::ids::FileId;
use cpl_db::db::{Db, Query};
use cpl_items::modules::{self, PROGRAM};
use std::sync::Arc;

const BASE: &str = "fn f(x: Int) -> Int:\n    x + 1\n\nfn g(y: Int) -> Int:\n    f(y)\n";

/// A database holding std and `src` as the program.
fn held(src: &str) -> (Db, FileId) {
    let (db, root) = (Db::default(), FileId::new(PROGRAM));
    set_std(&db, &crate::front::host::std_texts(None)).unwrap();
    db.set::<Source>(root.clone(), src.into()).unwrap();
    (db, root)
}

/// The answer before and after `src` replaces `BASE`, each from its own compute.
fn across(src: &str) -> (bool, usize) {
    let (db, root) = held(BASE);
    let before = db.get::<Declared>(&root).unwrap();
    db.set::<Source>(root.clone(), src.into()).unwrap();
    let after = db.get::<Declared>(&root).unwrap();
    (before == after, db.computed()["decls"])
}

#[test]
fn range_ends_follow_long_constant_chains_and_reject_cycles() {
    use super::{compile, raw, Checks, Roots};
    let mut source = String::from("const N0 = 1\n");
    for i in 1..=80 {
        source.push_str(&format!("const N{i} = N{} + 1\n", i - 1));
    }
    source.push_str("type IndexRange = 0..=N80\nlet n: IndexRange = 81\nprint(n)\n");
    let check = |s: &str| compile(s, &Roots::std(), true, None, Checks::CHECKED);
    let program = check(&source).expect("finite chain");
    assert_eq!(raw(&program).output, "81\n");
    let cyclic = source.replace("N0 = 1", "N0 = N80");
    assert!(check(&cyclic).is_err());
}

/// An impl `let` reads the same header bounds as a written method.
#[test]
fn an_impl_let_needs_the_domain_on_its_header() {
    use super::{compile, raw, Checks, Roots};

    let src = "struct Sub<B>(bits: Int)\nimpl Index for Sub<B>:\n    let count = 1 << B.count\n    @get fn ord(self) -> Int = bits\n    fn nth(k: Int) -> Sub<B> = Sub(k)\ndomain V = 0..3\nprint(Sub<V>.count)\n";
    let errors = compile(src, &Roots::std(), true, None, Checks::CHECKED)
        .err()
        .expect("missing domain bound");
    assert!(errors
        .iter()
        .any(|d| d.message.contains("`B.count` needs a bound")));
    let bounded = src.replace("for Sub<B>", "for Sub<B: Domain>");
    let c = compile(&bounded, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
    assert_eq!(raw(&c).output, "8\n");
}

#[test]
fn a_generic_body_cannot_change_a_domain_signature() {
    let src = "fn size<D>(d: D) -> Int = 0\n";
    let (db, root) = held(src);
    let read = || db.get::<Declared>(&root).unwrap();
    let before = read();
    db.set::<Source>(root.clone(), src.replace("0", "D.count").into())
        .unwrap();
    assert!(before == read());
    assert_eq!(db.computed()[Declared::NAME], 1);
    db.set::<Source>(root.clone(), src.replace("<D>", "<D: Domain>").into())
        .unwrap();
    assert!(before != read());
    assert_eq!(db.computed()[Declared::NAME], 2);
}

#[test]
fn domain_slots_follow_signatures_through_long_paths_and_cycles() {
    let mut src = String::from("struct Layer0<V>(values: [V]Int)\ntrait Step0(Domain)\n");
    for i in 1..=12 {
        let prev = i - 1;
        src.push_str(&format!(
            "struct Layer{i}<V>(inner: Layer{prev}<V>)\ntrait Step{i}(Step{prev})\n"
        ));
    }
    src.push_str(concat!(
        "struct Pair<A, B>(link: List<Pair<B, A>>, data: [A]Int)\n",
        "struct Ring<T>(link: List<Ring<T>>)\n",
        "struct Other<T>:\n",
        "    fn sibling(self, a: [T]Int) -> Int = T.count\n",
        "    fn plain(self) -> Int = 0\n",
        "fn implicit(g: Layer12<V>) -> Int = V.count\n",
        "fn explicit<V>(g: Layer12<V>) -> Int = V.count\n",
        "fn bounded<V: Step12>(v: V) -> Int = V.count\n",
        "fn product<A, B>(a: [(A, B)]Int) -> Int = A.count + B.count\n",
        "fn recursive<A, B>(p: Pair<A, B>) -> Int = B.count\n",
        "fn cycle<T>(r: Ring<T>) -> Int = 0\n",
        "fn result<V>() -> Layer12<V> = result()\n",
    ));
    let (db, root) = held(&src);
    let d = db.get::<Declared>(&root).unwrap().0;
    for (name, expected) in [
        ("implicit", &[0][..]),
        ("explicit", &[0]),
        ("bounded", &[0]),
        ("product", &[0, 1]),
        ("recursive", &[0, 1]),
        ("cycle", &[]),
        ("result", &[0]),
        ("sibling", &[0]),
        ("plain", &[]),
    ] {
        let f = d
            .fns
            .ids()
            .find(|&f| d.fns[f].module == d.program && d.fns[f].name == name)
            .unwrap_or_else(|| panic!("missing {name}"));
        assert_eq!(
            d.domain_params.get(&f).map_or(&[][..], Vec::as_slice),
            expected,
            "{name}"
        );
    }
}

#[test]
fn recursive_fields_share_sets_only_within_their_cycle() {
    use crate::front::{answers::StructSetsOf, queries::Scope};
    use cpl_ty::ty::{SetTy, Ty};

    let source = "type Children = List<B>\n\
        struct A(kids: Children, f: Int -> Int)\n\
        struct B(kids: List<A>, g: Int -> Int)\n\
        struct Pair(left: A, middle: Int -> Int, right: A)\n\
        struct Empty(kids: List<Empty>)\n\
        struct WithDefault<T = Int>(f: T -> T)\n\
        struct UsesDefault(inner: WithDefault)\n";
    let (db, root) = held(source);
    let scope = Scope::Program(root.clone());
    for cycle in [true, false, true] {
        let text = if cycle {
            source.to_owned()
        } else {
            source.replace("List<A>", "List<Int>")
        };
        db.set::<Source>(root.clone(), text.into()).unwrap();
        let d = db.get::<Declared>(&root).unwrap().0;
        let row = |name: &str, count| {
            let s = d
                .structs
                .ids()
                .find(|&s| d.structs[s].module == d.program && d.structs[s].name == name)
                .unwrap();
            assert_eq!(d.structs[s].n_sets, count, "{name}");
            assert_eq!(
                db.get::<StructSetsOf>(&(scope.clone(), s)).unwrap(),
                count,
                "{name}"
            );
            &d.structs[s].fields
        };
        let a = row("A", 2);
        let b = row("B", if cycle { 2 } else { 1 });
        row("Empty", 0);
        row("UsesDefault", 1);
        let pair = row("Pair", 5);
        let sets = |ty: &Ty| {
            let Ty::Struct(_, _, sets) = ty else {
                panic!("{ty:?}")
            };
            sets.clone()
        };
        let callback = |ty: &Ty| {
            let Ty::Fn(_, _, SetTy::Param(i)) = ty else {
                panic!("{ty:?}")
            };
            *i
        };
        let first = [SetTy::Param(0), SetTy::Param(1)];
        assert_eq!(sets(&pair[0].1), first);
        assert_eq!(callback(&pair[1].1), 2);
        assert_eq!(sets(&pair[2].1), [SetTy::Param(3), SetTy::Param(4)]);
        if cycle {
            for fields in [a, b] {
                let Ty::Struct(_, args, _) = &fields[0].1 else {
                    panic!()
                };
                assert_eq!(sets(&args[0]), first);
            }
            let mut callbacks = [callback(&a[1].1), callback(&b[1].1)];
            callbacks.sort();
            assert_eq!(callbacks, [0, 1]);
        } else {
            assert_eq!(callback(&a[1].1), 1);
            assert_eq!(callback(&b[1].1), 0);
        }
    }
}

#[test]
fn an_unrelated_signature_edit_keeps_the_struct_head_cached() {
    use crate::front::{answers::StructHeadOf, queries::Scope};

    let source = "struct A<T>(x: T)\nstruct B(y: Int)\n";
    let (db, root) = held(source);
    let d = db.get::<Declared>(&root).unwrap().0;
    let a = d
        .structs
        .ids()
        .find(|&s| d.structs[s].module == d.program && d.structs[s].name == "A")
        .unwrap();
    let key = (Scope::Program(root.clone()), a);
    let read = || db.get::<StructHeadOf>(&key).unwrap();
    let head = read();
    assert_eq!(head.0.as_ref().as_ref().unwrap().generics, ["T"]);
    let before = db.computed()[StructHeadOf::NAME];
    db.set::<Source>(root.clone(), source.replace("Int", "Bool").into())
        .unwrap();
    assert_eq!(head, read());
    assert_eq!(db.computed()[StructHeadOf::NAME], before);
    db.set::<Source>(root.clone(), source.replace("x: T", "value: T").into())
        .unwrap();
    assert_ne!(head, read());
    db.set::<Source>(root.clone(), format!("{source}struct A(x: Int)\n").into())
        .unwrap();
    let siblings = read();
    let arity = siblings
        .0
        .as_ref()
        .as_ref()
        .unwrap()
        .arity
        .as_ref()
        .unwrap();
    assert_eq!(arity.iter().map(|(_, n)| *n).collect::<Vec<_>>(), [1, 0]);
    db.set::<Source>(root, source.into()).unwrap();
    assert_eq!(head, read());
}

#[test]
fn a_body_edit_leaves_decls_equal() {
    let longer = BASE.replace("x + 1", "x * 10 + (x - 1)");
    assert_eq!(across(&longer), (true, 1), "made once");
}

/// Reuse a live database across edits that change declarations inside a
/// body and the operator resolved from the base library. Compare every
/// table against a fresh read of the loaded modules at each revision.
#[test]
fn keyed_forms_follow_body_declarations_and_operator_heads() {
    let db = crate::tests::warm();
    let std = db.get::<crate::front::StdDecls>(&()).unwrap();
    let src = concat!(
        "struct N: n: Int\n",
        "fn (a: N) + (b: N) -> N = N(a.n + b.n)\n",
        "fn f() -> Int:\n",
        "    struct Pt: x: Int\n",
        "    let a = read<\"add\" | \"del\">()\n",
        "    let b = read<\"add\" | \"del\">()\n",
        "    Pt(1).x\n",
    );
    for text in [
        src.to_owned(),
        src.replacen("\"add\"", "\"put\"", 1),
        src.replace("x: Int", "y: Int"),
        src.replace("+ (b: N)", "- (b: N)"),
        src.replace("+ (b: N)", "+ (b: )"),
    ] {
        let root = super::program(&db, &text, &super::Roots::std());
        let got = db.get::<Declared>(&root).unwrap().0;
        let load = crate::front::load(&db, &root);
        let fresh = cpl_items::decls::collect(&std.0, &load.modules, &load.seen, &load.prelude);
        let differ = super::std_groups::decls_differ(&got, &fresh);
        assert!(differ.is_empty(), "{differ:?} for {text}");
    }
    assert_eq!(db.computed()["operator_head"], 2);
}

#[test]
fn a_diagnostic_name_depends_only_on_its_top_value() {
    use crate::db_items::{read::DeclRead, DbItems};
    use crate::linked::Scope;
    use cpl_items::views::Items;

    let (db, root) = held("let limit = 1\n");
    let scope = Scope::Program(root.clone());
    let d = db.get::<Declared>(&root).unwrap().0;
    let limit = &d.top_values[0];
    let read = || DbItems::new(&db, &scope).top_name(limit.id);
    assert_eq!(read(), Some(limit.name));
    let before = db.computed()[DeclRead::NAME];
    db.set::<Source>(root.clone(), "let limit = 1\nlet other = 2\n".into())
        .unwrap();
    assert_eq!(read(), Some(limit.name));
    assert_eq!(db.computed()[DeclRead::NAME], before);
    db.set::<Source>(root, "".into()).unwrap();
    assert_eq!(read(), None);
}

#[test]
fn a_domain_argument_follows_the_impl_but_ignores_unrelated_signatures() {
    use crate::db_items::{read::DeclRead, DbItems};
    use crate::linked::Scope;
    use cpl_items::views::FnFacts;

    let base = "trait Tg<V>:\n    fn tgt(self) -> V\n";
    let with_impl = format!("{base}impl<V: Domain> Tg<V> for V:\n    fn tgt(self) -> V = self\n");
    let (db, root) = held(base);
    let scope = Scope::Program(root.clone());
    let d = db.get::<Declared>(&root).unwrap().0;
    let tr = d.traits.ids().find(|&t| d.traits[t].name == "Tg").unwrap();
    let read = || DbItems::new(&db, &scope).arg_may_be_domain(tr, 0);
    assert!(!read());
    db.set::<Source>(root.clone(), with_impl.clone().into())
        .unwrap();
    assert!(read());
    let before = db.computed()[DeclRead::NAME];
    let unrelated = format!("{with_impl}fn extra() -> Int = 1\n");
    db.set::<Source>(root.clone(), unrelated.into()).unwrap();
    assert!(read());
    assert_eq!(db.computed()[DeclRead::NAME], before);
    db.set::<Source>(root.clone(), with_impl.replace(": Domain", "").into())
        .unwrap();
    assert!(!read());
    db.set::<Source>(root.clone(), with_impl.into()).unwrap();
    assert!(read());
    db.set::<Source>(root, base.into()).unwrap();
    assert!(!read());
}

#[test]
fn row_ownership_does_not_request_signatures() {
    use crate::front::answers::{RowOwnersOf, SignatureOf};
    use crate::front::queries::Scope;

    let (db, root) = held(BASE);
    let scope = Scope::Program(root.clone());
    db.get::<Declared>(&root).unwrap();
    let before = db.computed().get(SignatureOf::NAME).copied();
    let owners = db.get::<RowOwnersOf>(&scope).unwrap();
    assert_eq!(db.computed().get(SignatureOf::NAME).copied(), before);
    db.set::<Source>(root, BASE.replace("x: Int", "x: Bool").into())
        .unwrap();
    assert!(db.get::<RowOwnersOf>(&scope).unwrap() == owners);
    assert_eq!(db.computed().get(SignatureOf::NAME).copied(), before);
}

#[test]
fn program_indexes_share_one_item_scan_and_follow_added_rows() {
    use crate::front::answers::{MethodsOf, ProgramSignatureItems, RowOwnersOf};
    use crate::front::queries::Scope;

    let (db, root) = held(BASE);
    let scope = Scope::Program(root.clone());
    let indexes = || {
        db.get::<MethodsOf>(&scope).unwrap();
        db.get::<RowOwnersOf>(&scope).unwrap()
    };
    let before = indexes();
    assert_eq!(db.computed()[ProgramSignatureItems::NAME], 1);
    db.set::<Source>(root.clone(), format!("{BASE}fn h() -> Int = 1\n").into())
        .unwrap();
    assert!(indexes() != before);
    assert_eq!(db.computed()[ProgramSignatureItems::NAME], 2);
    db.set::<Source>(root, BASE.into()).unwrap();
    assert!(indexes() == before);
}

#[test]
fn slow_a_signature_edit_changes_decls() {
    for edit in [
        BASE.replace("fn f(x: Int) -> Int", "fn f(x: Int, z: Int) -> Int"),
        BASE.replace("fn g(y: Int) -> Int", "fn g(y: Int) -> Bool"),
        BASE.replace("fn g(y: Int)", "fn h(y: Int)"),
    ] {
        assert_eq!(across(&edit), (false, 2), "{edit}");
    }
}

/// Programs reaching many std modules, so most of std's names and views are in the answer.
const WIDE: [&str; 3] = [
    include_str!("../../tests/programs/t14_domain_rec.cp"),
    include_str!("../../tests/programs/a_gen_07_generic_with_callers_domain.cp"),
    include_str!(
        "../../../../spec/conformance/std-graph/functional-walks-match-brute-with-jump-pointers.cp"
    ),
];

/// Two databases build the same answer, whatever order their maps keep: syms are numbered,
/// and views filled, in name order.
#[test]
fn slow_equal_programs_from_two_databases_give_equal_decls() {
    for src in [BASE].into_iter().chain(WIDE) {
        let ((a, ra), (b, rb)) = (held(src), held(src));
        let (x, y) = (
            a.get::<Declared>(&ra).unwrap(),
            b.get::<Declared>(&rb).unwrap(),
        );
        assert!(x == y && !Arc::ptr_eq(&x.0, &y.0), "{src}");
    }
}

/// An edit to one std module parses that module again and no other.
#[test]
fn slow_a_std_edit_parses_only_its_module() {
    let (db, root) = held(BASE);
    let texts = crate::front::host::std_texts(None);
    db.get::<Declared>(&root).unwrap();
    let (name, text) = texts.last().unwrap();
    let edited: Arc<str> = format!("{text}\n").into();
    db.set::<Source>(modules::std_file(name), edited).unwrap();
    db.get::<Declared>(&root).unwrap();
    assert_eq!(
        db.computed()[crate::front::StdParsed::NAME],
        texts.len() + 1
    );
}

/// Each std module's forms in manifest order.
fn std_reads(db: &Db) -> Vec<Arc<cpl_items::decls::read::ModuleRead>> {
    let manifest = db
        .get::<crate::front::LibManifest>(&cpl_base::ids::LibId::Std)
        .unwrap();
    manifest
        .module_map
        .keys()
        .iter()
        .map(|key| db.get::<crate::front::ModuleForms>(key).unwrap())
        .collect()
}

/// Only the edited item's forms are reread. Module membership and
/// every module fold stay equal and cached.
#[test]
fn slow_a_std_body_edit_stops_at_the_changed_item() {
    let (db, root) = held(BASE);
    let texts = crate::front::host::std_texts(None);
    db.get::<Declared>(&root).unwrap();
    let before = std_reads(&db);
    let counts = db.computed();
    let (name, text) = texts.iter().find(|(n, _)| n == "std.geometry").unwrap();
    let edited = text.replacen("    var a = a0\n", "    var a = a0 + 0\n", 1);
    assert_ne!(edited, **text);
    db.set::<Source>(modules::std_file(name), edited.into())
        .unwrap();
    db.get::<Declared>(&root).unwrap();
    for ((n, _), (a, b)) in texts.iter().zip(before.iter().zip(std_reads(&db))) {
        assert!(*a == b && (Arc::ptr_eq(a, &b)), "{n}");
    }
    let after = db.computed();
    let items = crate::front::ItemForms::NAME;
    assert_eq!(after[items], counts[items] + 1);
    let modules = crate::front::ModuleForms::NAME;
    assert_eq!(after[modules], counts[modules]);
}

/// A body edit that writes no new record reads only its module's `std_records` again, to an
/// equal answer; one that writes a new record shape changes that module's answer alone.
#[test]
fn slow_a_std_body_edit_writes_its_records_again_and_no_others() {
    let (db, root) = held(BASE);
    let texts = crate::front::host::std_texts(None);
    let records = |db: &Db| -> Vec<crate::front::StdWritten> {
        (texts.iter())
            .map(|(n, _)| db.get::<crate::front::StdRecords>(n).unwrap())
            .collect()
    };
    db.get::<Declared>(&root).unwrap();
    let before = records(&db);
    let (name, text) = texts.iter().find(|(n, _)| n == "std.geometry").unwrap();
    let body = text.replacen("    var a = a0\n", "    var a = a0 + 0\n", 1);
    db.set::<Source>(modules::std_file(name), body.into())
        .unwrap();
    db.get::<Declared>(&root).unwrap();
    for ((n, _), (a, b)) in texts.iter().zip(before.iter().zip(records(&db))) {
        assert!(*a == b && (n == name || Arc::ptr_eq(&a.0, &b.0)), "{n}");
    }
    assert_eq!(
        db.computed()[crate::front::StdRecords::NAME],
        texts.len() + 1
    );
    let shaped = text.replacen(
        "    var a = a0\n",
        "    let qr = (qq: a0, rr: b0)\n    var a = a0\n",
        1,
    );
    assert_ne!(shaped, **text);
    db.set::<Source>(modules::std_file(name), shaped.into())
        .unwrap();
    for ((n, _), (a, b)) in texts.iter().zip(before.iter().zip(records(&db))) {
        assert_eq!(*a == b, n != name, "{n}");
    }
}

/// An edit off a std module's `use` lines leaves every module's `std_imports` answer equal,
/// and an edit to one changes that module's.
#[test]
fn slow_a_std_edit_off_its_uses_leaves_its_imports_equal() {
    let (db, root) = held(BASE);
    let texts = crate::front::host::std_texts(None);
    let imports = |db: &Db| -> Vec<crate::front::StdUses> {
        (texts.iter())
            .map(|(n, _)| db.get::<crate::front::StdImports>(n).unwrap())
            .collect()
    };
    db.get::<Declared>(&root).unwrap();
    let before = imports(&db);
    let (name, text) = texts.iter().find(|(n, _)| n == "std.geometry").unwrap();
    let body = text.replacen("    var a = a0\n", "    var a = a0 + 0\n", 1);
    let sig = body.replacen("fn igcd(a0: Int, b0: Int)", "fn igcd(a0: Int, b0: I64)", 1);
    for edited in [body, sig] {
        db.set::<Source>(modules::std_file(name), edited.into())
            .unwrap();
        db.get::<Declared>(&root).unwrap();
        for ((n, _), (a, b)) in texts.iter().zip(before.iter().zip(imports(&db))) {
            assert!(*a == b && (n == name || Arc::ptr_eq(&a.0, &b.0)), "{n}");
        }
    }
    let used = format!("use std.math.{{gcd}}\n{text}");
    db.set::<Source>(modules::std_file(name), used.into())
        .unwrap();
    let i = texts.iter().position(|(n, _)| n == name).unwrap();
    assert!(before[i] != imports(&db)[i]);
}

/// A signature edit in one std module changes that module's `module_forms` answer.
#[test]
fn a_std_signature_edit_changes_its_read() {
    let (db, _) = held(BASE);
    let texts = crate::front::host::std_texts(None);
    let before = std_reads(&db);
    let (name, text) = texts.iter().find(|(n, _)| n == "std.geometry").unwrap();
    let edited = text.replacen("fn igcd(a0: Int, b0: Int)", "fn igcd(a0: Int, b0: I64)", 1);
    assert_ne!(edited, **text);
    db.set::<Source>(modules::std_file(name), edited.into())
        .unwrap();
    let i = texts.iter().position(|(n, _)| n == name).unwrap();
    assert!(before[i] != std_reads(&db)[i]);
}

/// A program's declarations rebuilt from its item signatures, module answers and facts are the
/// declarations `decls` collected (items.md 7a (j) (1)).
#[test]
fn a_program_rebuilt_from_its_answers_is_its_decls() {
    use crate::front::answers::{ItemRowsOf, ModuleAnswerOf, SignatureOf};
    use cpl_items::decls::{Answers, Decls, LibFacts};
    let src = "@derive\ntrait Twin:\n    fn twin(self) -> Self\nimpl Twin for Int:\n    fn twin(self) -> Int = self * 2\nstruct P:\n    a: Int\n    b: Int\nfn f(p: P) -> Int = p.a\nlet p = P(1, 2).twin()\nprint(f(p))\n";
    let db = crate::tests::warm();
    let root = super::program(&db, src, &super::Roots::std());
    let d = db.get::<Declared>(&root).unwrap().0;
    let scope = crate::front::queries::Scope::Program(root.clone());
    let rows = db.get::<ItemRowsOf>(&scope).unwrap().0;
    let items: Vec<_> = (rows.items())
        .map(|i| {
            (
                i.clone(),
                db.get::<SignatureOf>(&(scope.clone(), i.clone()))
                    .unwrap()
                    .0,
            )
        })
        .collect();
    let modules: Vec<_> = (0..d.module_names.len())
        .map(|m| {
            Option::clone(
                &ModuleAnswerOf::at(&db, &scope, cpl_items::decls::ModId(m))
                    .unwrap()
                    .0,
            )
            .unwrap()
        })
        .collect();
    let facts = LibFacts::of(&d);
    let r = Decls::rebuilt(Answers {
        syntax: d.syntax.clone(),
        items: &items,
        modules: &modules,
        facts: &facts,
    })
    .expect("rebuilds");
    let differ = super::std_groups::decls_differ(&r, &d);
    assert!(differ.is_empty(), "{differ:?}");
    assert!(r == *d);
}

/// A function signature edit in another module cannot affect the
/// core's record home or the names declared by unrelated modules.
#[test]
fn slow_a_signature_edit_rechecks_only_its_modules_names() {
    use crate::front::{answers::OwnNamesOf, CoreFirst, LibManifest, ModuleItems};
    use cpl_base::ids::LibId;

    let (db, _) = held(BASE);
    let manifest = db.get::<LibManifest>(&LibId::Std).unwrap();
    let keys = manifest.module_map.keys();
    let core = &keys[manifest.core.unwrap()];
    let names = || {
        keys.iter()
            .map(|key| db.get::<OwnNamesOf>(key).unwrap().0)
            .collect::<Vec<_>>()
    };
    let before = names();
    let items = db.get::<ModuleItems>(core).unwrap();
    let first = db.get::<CoreFirst>(&()).unwrap();
    assert_eq!(first.as_ref(), items.first());
    let first_count = db.computed()[CoreFirst::NAME];
    let count = db.computed()[OwnNamesOf::NAME];
    let source = modules::std_file("std.geometry");
    let text = db.input::<Source>(&source).unwrap().unwrap();
    let edited = text.replacen("fn igcd(a0: Int, b0: Int)", "fn igcd(a0: Int, b0: I64)", 1);
    assert_ne!(edited, &*text);
    db.set::<Source>(source, edited.into()).unwrap();
    let after = names();
    assert_eq!(db.computed()[OwnNamesOf::NAME], count + 1);
    assert_eq!(db.get::<CoreFirst>(&()).unwrap(), first);
    assert_eq!(db.computed()[CoreFirst::NAME], first_count);
    assert!(Arc::ptr_eq(&items, &db.get::<ModuleItems>(core).unwrap()));
    for (i, key) in keys.iter().enumerate() {
        if &*key.path != "std.geometry" {
            assert!(Arc::ptr_eq(&before[i], &after[i]), "{key:?}");
        }
    }
}

#[test]
fn optional_mut_copies_follow_calls_without_adding_declarations() {
    use super::{compile, raw, Checks, Roots};

    // More than one machine word. A sparse call still needs just one copy.
    let params = (0..70)
        .map(|i| format!("p{i}: ?mut Int = None"))
        .collect::<Vec<_>>()
        .join(", ");
    let src = format!(
        "fn change({params}):\n    if let x = p69:\n        x += 3\n    if let x = p0:\n        x += 7\nvar v = 1\nchange(p69: mut v)\nchange(p0: mut v)\nchange(p69: mut v)\nprint(v)\n"
    );
    let (db, root) = held(&src);
    let d = db.get::<Declared>(&root).unwrap().0;
    let rows = d
        .fns
        .ids()
        .filter(|&f| d.fns[f].module == d.program && d.fns[f].name == "change");
    assert_eq!(rows.count(), 1);
    let c = compile(&src, &Roots::std(), true, None, Checks::CHECKED).expect("compiles");
    assert_eq!(raw(&c).output, "14\n");
}

#[test]
fn optional_mut_positions_compose_with_nested_contexts_and_checks() {
    use super::{compile, raw, Checks, Roots};
    let src = r#"
context opt:
    k: Int = 1
fn bump(x: ?mut Int = None, y: ?mut Int = None) uses opt, checks:
    if let a = x:
        a += opt.k
    if let b = y:
        b -= opt.k
var v = 1
with opt(k: 10):
    bump(mut v)
    with opt(k: 3):
        bump(y: mut v)
    with checks(bounds: off):
        bump(mut v)
bump(y: mut v)
print(v)
"#;
    let c = compile(src, &Roots::std(), true, None, Checks::CHECKED).expect("nested copies");
    assert_eq!(raw(&c).output, "17\n");
}

#[test]
fn alias_cycles_follow_record_rests_and_respect_shadowing() {
    use super::{compile, raw, Checks, Roots};

    let src = "type A = B<Int>\ntype B<A> = A\nlet x: A = 1\nprint(x)\n";
    let c = compile(src, &Roots::std(), true, None, Checks::CHECKED).expect("generic shadows A");
    assert_eq!(raw(&c).output, "1\n");

    let cycle =
        "type A = (x: Int, ..B without (y))\ntype B = (y: Int, ..A without (x))\ntype C = A\n";
    let errors = compile(cycle, &Roots::std(), true, None, Checks::CHECKED)
        .err()
        .expect("cycle");
    let messages: Vec<_> = errors.iter().map(|e| e.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "type alias `A` is defined by itself, so it names no type",
            "type alias `B` is defined by itself, so it names no type",
        ]
    );
}

#[test]
fn deeply_separated_impls_meet_when_the_leaf_bound_arrives() {
    let mut src = String::from(
        "trait Tag:\n    fn tag(self) -> Int\n\
         struct Wrap<T>(value: T)\n\
         impl<T: Tag> Tag for Wrap<T>:\n    fn tag(self) -> Int = 1\n\
         trait Pick<T>:\n    fn pick(self, x: T) -> Int\n\
         struct P(k: Int)\n\
         impl<T: Tag> Pick<T> for P:\n    fn pick(self, x: T) -> Int = 1\n",
    );
    let nested = (0..8).fold(String::from("Int"), |ty, _| format!("Wrap<{ty}>"));
    src.push_str(&format!(
        "impl Pick<{nested}> for P:\n    fn pick(self, x: {nested}) -> Int = 2\n"
    ));
    let (db, root) = held(&src);
    let before = db.get::<Declared>(&root).unwrap().0;
    assert!(before.misdeclared.is_empty(), "{:?}", before.misdeclared);
    src.push_str("impl Tag for Int:\n    fn tag(self) -> Int = 1\n");
    db.set::<Source>(root.clone(), src.into()).unwrap();
    let after = db.get::<Declared>(&root).unwrap().0;
    assert_eq!(after.misdeclared.len(), 1);
    assert!(after.misdeclared[0]
        .2
        .contains("this impl of `Tag` gives the last bound"));
}

#[test]
fn trait_proofs_follow_long_chains_and_stop_on_cycles() {
    use cpl_items::decls::{Impls, TraitRef};
    use cpl_ty::ty::Ty;

    let mut src = String::from(
        "struct Wrap<T>(value: T)\ntrait Tag:\n    fn tag(self) -> Int\n\
        impl Tag for Int:\n    fn tag(self) -> Int = self\n\
        impl<T: Tag> Tag for Wrap<T>:\n    fn tag(self) -> Int = 1\n",
    );
    src.push_str(
        "trait Left:\n    fn left(self) -> Int\ntrait Right:\n    fn right(self) -> Int\n\
        impl<T: Left> Right for T:\n    fn right(self) -> Int = 0\n\
        impl<T: Right> Left for T:\n    fn left(self) -> Int = 0\n",
    );
    let (db, root) = held(&src);
    let d = db.get::<Declared>(&root).unwrap().0;
    assert!(d.misdeclared.is_empty(), "{:?}", d.misdeclared);
    let goal = |name: &str| TraitRef {
        tr: d
            .traits
            .ids()
            .find(|&id| d.traits[id].name == name)
            .unwrap(),
        args: Vec::new(),
    };
    let wrap = d
        .structs
        .ids()
        .find(|&id| d.structs[id].name == "Wrap")
        .unwrap();
    let nested = |t| (0..40).fold(t, |t, _| Ty::Struct(wrap, vec![t], vec![]));
    let impls = Impls::of(&*d);
    let tag = goal("Tag");
    assert!(impls.holds(&nested(Ty::Int), &tag));
    assert!(impls.choose(&nested(Ty::Int), &tag).is_some());
    assert_eq!(impls.unmet_root(&nested(Ty::Bool), &tag).0, Ty::Bool);
    assert!(!impls.holds(&Ty::Int, &goal("Left")));
    assert!(!impls.holds(&Ty::Int, &goal("Right")));
}

#[test]
fn only_the_last_bound_is_rejected_in_either_order() {
    let base = "trait A:\n    fn a(self) -> Int\n\
                trait B:\n    fn b(self) -> Int\n\
                trait Pick<T>:\n    fn pick(self, x: T) -> Int\n\
                struct P(k: Int)\n\
                impl<T: A + B> Pick<T> for P:\n    fn pick(self, x: T) -> Int = 1\n\
                impl Pick<Int> for P:\n    fn pick(self, x: Int) -> Int = 2\n";
    let (db, root) = held(base);
    let add = |tr: &str| {
        format!(
            "impl {tr} for Int:\n    fn {}(self) -> Int = 1\n",
            tr.to_lowercase()
        )
    };
    for (first, last) in [("A", "B"), ("B", "A")] {
        let prefix = format!("{base}{}", add(first));
        db.set::<Source>(root.clone(), prefix.clone().into())
            .unwrap();
        let before = db.get::<Declared>(&root).unwrap().0;
        assert!(before.misdeclared.is_empty(), "{:?}", before.misdeclared);
        let both = format!("{prefix}{}", add(last));
        db.set::<Source>(root.clone(), both.into()).unwrap();
        let after = db.get::<Declared>(&root).unwrap().0;
        assert_eq!(after.misdeclared.len(), 1);
        assert!(after.misdeclared[0]
            .2
            .contains(&format!("this impl of `{last}` gives the last bound")));
        assert_eq!(after.absent, before.absent);
        assert_eq!(after.impls.len(), before.impls.len());
    }
}
