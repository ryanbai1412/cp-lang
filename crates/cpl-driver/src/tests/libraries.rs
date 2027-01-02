//! What a `[libs]` library declares and how it is checked: as a program's and as std's own,
//! with no std privilege (§11.6).

use super::*;

/// A `[libs]` module fills roles as std does: its second `@role(cuts)` struct, beside core's
/// `Cut`, is a duplicate (R06.4.12).
#[test]
fn a_library_second_marked_declaration_is_a_duplicate() {
    let dir = std::env::temp_dir().join(format!("cpl-marker-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("kit")).unwrap();
    std::fs::write(dir.join("cp.toml"), "[libs]\nkit = \"kit\"\n").unwrap();
    let lib = "@role(cuts)\npub struct MyCut:\n    k: Int\npub fn one() -> Int = 1\n";
    std::fs::write(dir.join("kit/m.cp"), lib).unwrap();
    let src = "use kit.m.{one}\nprint(one())\n";
    let got = compile(
        src,
        &crate::front::host::roots_from(&dir),
        false,
        None,
        Checks::CHECKED,
    );
    std::fs::remove_dir_all(&dir).unwrap();
    let ds: Vec<String> = got
        .err()
        .expect("rejected")
        .iter()
        .map(|d| d.to_string())
        .collect();
    assert!(
        ds.iter()
            .any(|d| d.contains("E0202: a second declaration marked `@role(cuts)`")),
        "{ds:?}"
    );
}

/// Only the program gets the prelude (R11.3.1): a `[libs]` module, user or std, names what it
/// uses, so its bare `gcd` is not in scope where the program's is.
#[test]
fn a_library_gets_no_prelude() {
    let dir = std::env::temp_dir().join(format!("cpl-no-prelude-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("kit")).unwrap();
    std::fs::write(dir.join("cp.toml"), "[libs]\nkit = \"kit\"\n").unwrap();
    std::fs::write(dir.join("kit/m.cp"), "pub fn g() -> Int = gcd(4, 6)\n").unwrap();
    let src = "use kit.m.{g}\nprint(gcd(4, 6), g())\n";
    let got = compile(
        src,
        &crate::front::host::roots_from(&dir),
        false,
        None,
        Checks::CHECKED,
    );
    std::fs::remove_dir_all(&dir).unwrap();
    let ds: Vec<String> = (got.err().expect("rejected").iter())
        .map(|d| d.to_string())
        .collect();
    assert_eq!(
        ds,
        ["check: kit.m:1:21: E0201: no `gcd` in scope"],
        "{ds:?}"
    );
}

/// The modules std's own layer declares are std's, whatever else loads beside them: a `use`
/// fix offers a std module that exports a name, never a library's or the program's.
#[test]
fn std_modules_are_those_of_std_layer() {
    use cpl_items::views::Names;
    let dir = std::env::temp_dir().join(format!("cpl-of-std-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("kit")).unwrap();
    std::fs::write(dir.join("cp.toml"), "[libs]\nkit = \"kit\"\n").unwrap();
    std::fs::write(dir.join("kit/m.cp"), "pub fn one() -> Int = 1\n").unwrap();
    let (db, root) = alone(
        "use kit.m.{one}\npub fn two() -> Int = 2\nprint(one())\n",
        &crate::front::host::roots_from(&dir),
    );
    std::fs::remove_dir_all(&dir).unwrap();
    let loaded = crate::front::load(&db, &root);
    let d = decls::collect(
        &db.get::<crate::front::StdDecls>(&()).unwrap().0,
        &loaded.modules,
        &loaded.seen,
        &loaded.prelude,
    );
    let of = |name: &str| {
        let i = (d.module_names.iter()).position(|m| m == name);
        d.of_std[i.unwrap_or_else(|| panic!("{name}: {:?}", d.module_names))]
    };
    assert!(of("std.seq") && of("std.mo"));
    assert!(!of("kit.m") && !of(PROGRAM));
    let at = |n: &str| d.exporters(d.sym(n).expect(n));
    let names = |n: &str| {
        at(n)
            .iter()
            .map(|m| d.module_name(*m).to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(names("mo_order"), ["std.mo"]);
    assert!(at("one").is_empty() && at("two").is_empty());
}

/// A library's misdeclarations are a program's errors, said at once: two fns of one name and
/// one label set (R06.1.6), and a `@get` fn with a parameter that has no default (R02.6.6).
#[test]
fn a_library_misdeclaration_is_said_as_a_programs() {
    let dir = std::env::temp_dir().join(format!("cpl-misdeclared-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("kit")).unwrap();
    std::fs::write(dir.join("cp.toml"), "[libs]\nkit = \"kit\"\n").unwrap();
    let cases = [
        (
            "pub fn f(x: Int) -> Int = x\npub fn f(x: Str) -> Int = 0\npub fn one() -> Int = 1\n",
            "E0702",
        ),
        (
            "pub struct T(pub k: Int):\n    @get pub fn at(self, i: Int) -> Int = self.k + i\npub fn one() -> Int = 1\n",
            "E0317",
        ),
    ];
    for (lib, code) in cases {
        std::fs::write(dir.join("kit/m.cp"), lib).unwrap();
        let got = compile(
            "use kit.m.{one}\nprint(one())\n",
            &crate::front::host::roots_from(&dir),
            false,
            None,
            Checks::CHECKED,
        );
        let ds: Vec<String> = (got.err().expect("rejected").iter())
            .map(|d| d.to_string())
            .collect();
        assert!(ds.iter().any(|d| d.contains(code)), "{code}: {ds:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A library fn reached only through a trait, whose body has a type error, lowers that part to
/// a trap; a build that reaches it reports the error and is not clean, and one that does not
/// reach it runs.
#[test]
fn a_build_reaching_an_untyped_library_body_reports_it() {
    let dir = std::env::temp_dir().join(format!("cpl-untyped-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("kit")).unwrap();
    std::fs::write(dir.join("cp.toml"), "[libs]\nkit = \"kit\"\n").unwrap();
    let lib = "pub struct W:\n    pub v: Int\n\nimpl Show for W:\n    fn write_to(self, mut out: Str, sep: ?Str):\n        out.append(nope)\n";
    std::fs::write(dir.join("kit/m.cp"), lib).unwrap();
    let run = |src: &str| {
        compile(
            src,
            &crate::front::host::roots_from(&dir),
            false,
            None,
            Checks::CHECKED,
        )
    };
    let reached = run("use kit.m.{W}\nprint(W(1))\n");
    let unreached = run("use kit.m.{W}\nprint(W(1).v)\n");
    std::fs::remove_dir_all(&dir).unwrap();
    let ds: Vec<String> = (reached.err().expect("rejected").iter())
        .map(|d| d.to_string())
        .collect();
    assert!(
        ds.iter().any(|d| d.contains("no `nope` in scope")),
        "{ds:?}"
    );
    // The checker says it, for the build: link carries no diagnostic in.
    assert!(!ds.iter().any(|d| d.starts_with("link:")), "{ds:?}");
    let c = unreached.expect("an untyped body it never reaches leaves it clean");
    assert_eq!(c.run("").output, "1\n");
}

/// No std privilege (§11.6): a std module that fills no role, copied under a `[libs]` path,
/// checks and runs each of its cases as std's own does, given by `use` the names the prelude
/// gives.
#[test]
fn slow_a_std_module_copied_into_a_library_behaves_as_std() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let prelude = std::fs::read_to_string(root.join("std/prelude.cp")).unwrap();
    let dir = std::env::temp_dir().join(format!("cpl-no-privilege-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("kit")).unwrap();
    std::fs::write(dir.join("cp.toml"), "[libs]\nkit = \"kit\"\n").unwrap();
    // One database for every case, as an editor holds one: std's answers are made once.
    let db = super::derived();
    let said = |src: &str, roots: &Roots| -> String {
        let root = program(&db, src, roots);
        let build = Build::program(None, Checks::CHECKED);
        let shown = match crate::compile(&db, &root, false, &build, None) {
            Ok(c) => {
                let (a, b) = (raw(&c), c.run(""));
                format!(
                    "{}{:?}|{}{:?}",
                    a.output,
                    a.trap.is_some(),
                    b.output,
                    b.trap.is_some()
                )
            }
            Err(ds) => ds.iter().map(|d| format!("{d}\n")).collect(),
        };
        shown.replace("kit.", "std.").replace("kit/", "std/")
    };
    let mut ran = 0;
    for m in ["dsu", "fenwick"] {
        let text = std::fs::read_to_string(root.join(format!("std/{m}.cp"))).unwrap();
        assert!(
            !text.contains("@role("),
            "std.{m} fills no role, so its copy is all of it"
        );
        std::fs::write(dir.join(format!("kit/{m}.cp")), text).unwrap();
        let given: Vec<&str> = (prelude.lines())
            .find_map(|l| l.strip_prefix(&format!("use std.{m}.{{")))
            .map(|l| l.trim_end_matches('}').split(", ").collect())
            .unwrap_or_default();
        let cases = root.join(format!("spec/conformance/std-{m}"));
        let mut paths: Vec<_> = (std::fs::read_dir(cases).unwrap())
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "cp"))
            .collect();
        paths.sort();
        for path in paths {
            let src = std::fs::read_to_string(&path).unwrap();
            if src.contains("// file:") {
                continue;
            }
            let moved = src.replace(&format!("std.{m}.{{"), &format!("kit.{m}.{{"));
            let named: Vec<&str> = (given.iter().copied())
                .filter(|n| {
                    !moved
                        .lines()
                        .any(|l| l.contains(&format!("kit.{m}.")) && l.contains(n))
                })
                .collect();
            // The `use` takes a header comment's line, so every line keeps its number.
            let moved = match named.is_empty() {
                true => moved,
                false => moved.replacen(
                    "// ",
                    &format!("use kit.{m}.{{{}}} // ", named.join(", ")),
                    1,
                ),
            };
            assert_eq!(
                said(&src, &crate::front::host::roots_from(&dir)),
                said(&moved, &crate::front::host::roots_from(&dir)),
                "{}",
                path.display()
            );
            ran += 1;
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(ran > 30, "{ran} cases");
    // No std module's layer is made twice: a build reads std's declarations in one pass.
    let made = db.computed();
    assert_eq!(made.get("std_collected"), Some(&1), "{made:?}");
    assert_eq!(made.get("std_decls"), Some(&1), "{made:?}");
}

/// The base operator trait is resolved for a named library just as
/// for the entry file. Editing the library changes the impl in place.
#[test]
fn a_library_operator_follows_its_written_head() {
    use crate::front::{items::Libraries, queries::Declared, StdDecls};
    let db = warm();
    let root = FileId::new("main.cp");
    let roots = Roots::std().with([("kit".to_string(), "kit".into())]);
    db.set::<Libraries>(root.clone(), roots.libraries())
        .unwrap();
    db.set::<Source>(root.clone(), "use kit.m.{N}\n".into())
        .unwrap();
    let std = db.get::<StdDecls>(&()).unwrap();
    let mut previous = None;
    for op in ["+", "-", "+"] {
        let src = format!("pub struct N(x: Int)\nfn (a: N) {op} (b: N) -> N = N(a.x {op} b.x)\n");
        db.set::<Source>(FileId::new("kit/m.cp"), src.into())
            .unwrap();
        let d = db.get::<Declared>(&root).unwrap().0;
        let load = crate::front::load(&db, &root);
        let fresh = cpl_items::decls::collect(&std.0, &load.modules, &load.seen, &load.prelude);
        let differ = super::std_groups::decls_differ(&d, &fresh);
        assert!(differ.is_empty(), "{differ:?}");
        let impls: Vec<_> = d
            .impls
            .iter()
            .filter(|i| !i.derived && d.module_names[i.module.0] == "kit.m")
            .map(|i| i.trait_.clone())
            .collect();
        assert!(!impls.is_empty());
        assert!(Some(&impls) != previous.as_ref());
        previous = Some(impls);
    }
}

/// Loading another module first changes the table position, but the
/// original module and its inline children still have the same keys.
#[test]
fn module_keys_survive_insertion_and_distinguish_roots() {
    use crate::front::answers::OwnNamesOf;
    use crate::front::{items::Libraries, load, LibManifest};
    use cpl_base::ids::LibId;
    use cpl_db::db::Query;

    let db = warm();
    let source = "use kit.m.{one}\nprint(one())\n";
    let roots = Roots::std().with([("kit".to_string(), "kit".into())]);
    for path in ["kit/m.cp", "kit/n.cp"] {
        db.set::<Source>(
            FileId::new(path),
            "mod inner:\n    pub struct T\npub fn one() -> Int = 1\n".into(),
        )
        .unwrap();
    }
    let setup = |path: &str| {
        let root = FileId::new(path);
        db.set::<Libraries>(root.clone(), roots.libraries())
            .unwrap();
        db.set::<Source>(root.clone(), source.into()).unwrap();
        root
    };
    let kit = |root: &FileId| LibId::Named {
        root: root.clone(),
        name: "kit".into(),
    };
    let root = setup("a.cp");
    let other = setup("b.cp");
    let first = load(&db, &root);
    let manifest = db.get::<LibManifest>(&kit(&root)).unwrap();
    assert_eq!(&*manifest.names, ["kit.m.inner", "kit.m"]);
    let keys = manifest.module_map.keys();
    let scope = crate::front::queries::Scope::Program(root.clone());
    let answer = |key: &cpl_base::ids::ModRef| {
        db.get::<crate::front::answers::ModuleAnswerOf>(&(scope.clone(), key.clone()))
            .unwrap()
            .0
    };
    for key in keys {
        assert_eq!(answer(key).as_ref().as_ref().unwrap().name, &*key.path);
    }
    let second = db.get::<LibManifest>(&kit(&other)).unwrap();
    assert_ne!(keys, second.module_map.keys());
    let names = || {
        keys.iter()
            .map(|k| db.get::<OwnNamesOf>(k).unwrap().0)
            .collect::<Vec<_>>()
    };
    let before = names();
    let count = db.computed()[OwnNamesOf::NAME];
    db.set::<Source>(root.clone(), format!("use kit.n\n{source}").into())
        .unwrap();
    let next = load(&db, &root);
    for (a, b) in before.iter().zip(names()) {
        assert!(std::sync::Arc::ptr_eq(a, &b));
    }
    assert_eq!(db.computed()[OwnNamesOf::NAME], count);
    for key in keys {
        let old = first.module_map.position(key).unwrap();
        let new = next.module_map.position(key).unwrap();
        assert_eq!(old.0 + 2, new.0);
        assert_eq!(next.modules[new.0].name, &*key.path);
        assert_eq!(answer(key).as_ref().as_ref().unwrap().name, &*key.path);
    }
    db.set::<Source>(root.clone(), "use kit.n\n".into())
        .unwrap();
    for key in keys {
        assert!(answer(key).is_none());
    }
    let program = db.get::<LibManifest>(&LibId::Program(root)).unwrap();
    assert_eq!(&*program.names, [PROGRAM]);
}
