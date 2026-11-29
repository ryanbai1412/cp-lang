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
    let got = compile(src, &Roots::from(&dir), false, None, Checks::CHECKED);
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
    let got = compile(src, &Roots::from(&dir), false, None, Checks::CHECKED);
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
    use cpl_next_decls::views::Names;
    let dir = std::env::temp_dir().join(format!("cpl-of-std-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("kit")).unwrap();
    std::fs::write(dir.join("cp.toml"), "[libs]\nkit = \"kit\"\n").unwrap();
    std::fs::write(dir.join("kit/m.cp"), "pub fn one() -> Int = 1\n").unwrap();
    let (db, root) = alone(
        "use kit.m.{one}\npub fn two() -> Int = 2\nprint(one())\n",
        &Roots::from(&dir),
    );
    std::fs::remove_dir_all(&dir).unwrap();
    let loaded = modules::load(&db, &root);
    let d = decls::collect(
        &db.get::<modules::StdDecls>(&()).unwrap().0,
        &loaded.modules,
        &loaded.seen,
        &loaded.prelude,
        &loaded.group_of(modules::PROGRAM),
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
            &Roots::from(&dir),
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
    let run = |src: &str| compile(src, &Roots::from(&dir), false, None, Checks::CHECKED);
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
fn a_std_module_copied_into_a_library_behaves_as_std() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let prelude = std::fs::read_to_string(root.join("std/prelude.cp")).unwrap();
    let dir = std::env::temp_dir().join(format!("cpl-no-privilege-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("kit")).unwrap();
    std::fs::write(dir.join("cp.toml"), "[libs]\nkit = \"kit\"\n").unwrap();
    // One database for every case, as an editor holds one: std's answers are made once.
    let db = Db::default();
    crate::linked::set_std(&db, &modules::std_texts(None)).unwrap();
    let said = |src: &str, roots: &Roots| -> String {
        let root = program(&db, src, roots);
        let build = Build::program(None, Checks::CHECKED);
        let shown = match crate::compile(&db, &root, false, &build) {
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
                said(&src, &Roots::from(&dir)),
                said(&moved, &Roots::from(&dir)),
                "{}",
                path.display()
            );
            ran += 1;
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(ran > 30, "{ran} cases");
    // No std module's layer is made twice: each group once, and std's merge once.
    let groups = db.get::<modules::StdComponents>(&()).unwrap().len();
    let made = db.computed();
    assert_eq!(made.get("std_group"), Some(&groups), "{made:?}");
    assert_eq!(made.get("std_decls"), Some(&1), "{made:?}");
}

/// A library module's group is checked whole over what it reads, whichever program imports it:
/// an error in a body no program reaches is its group's to say, once (R11.2.6).
#[test]
fn a_library_group_says_an_unreached_bodys_error_once() {
    let dir = std::env::temp_dir().join(format!("cpl-lib-group-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("kit")).unwrap();
    std::fs::write(dir.join("cp.toml"), "[libs]\nkit = \"kit\"\n").unwrap();
    let lib = "pub struct W:\n    pub v: Int\n\nimpl Show for W:\n    fn write_to(self, mut out: Str, sep: ?Str):\n        out.append(nope)\n";
    std::fs::write(dir.join("kit/m.cp"), lib).unwrap();
    let (db, root) = alone("use kit.m.{W}\nprint(W(1).v)\n", &Roots::from(&dir));
    std::fs::remove_dir_all(&dir).unwrap();
    let libs = db.get::<crate::groups::LibModules>(&root).unwrap();
    assert_eq!(&libs[..], ["kit.m".to_string()]);
    let key = (crate::groups::GroupKey::lib(root, 0), None, Checks::CHECKED);
    let crate::linked::Shared(got) = db.get::<crate::groups::GroupBodies>(&key).unwrap();
    let ds: Vec<String> = (got.iter())
        .flat_map(|(_, ds)| ds.iter().map(|d| d.to_string()))
        .collect();
    let nope = ds.iter().filter(|d| d.contains("no `nope` in scope"));
    assert_eq!(nope.count(), 1, "{ds:?}");
}

/// `cpl check` of a library module says its group's errors, an unreached body's too, while a
/// program that never runs that body builds clean (R11.2.6).
#[test]
fn checking_a_library_module_says_an_unreached_bodys_error() {
    use crate::facade::{Layer, Session, Snapshot, World};
    let dir = std::env::temp_dir().join(format!("cpl-lib-check-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("kit")).unwrap();
    std::fs::write(dir.join("cp.toml"), "[libs]\nkit = \"kit\"\n").unwrap();
    let lib = "pub struct W:\n    pub v: Int\n\nimpl Show for W:\n    fn write_to(self, mut out: Str, sep: ?Str):\n        out.append(nope)\n";
    let (m, main) = (dir.join("kit/m.cp"), dir.join("main.cp"));
    std::fs::write(&m, lib).unwrap();
    let (m, main) = (m.display().to_string(), main.display().to_string());
    let snapshot = (Snapshot::new(World::Disk).with_file(&m, lib))
        .with_file(&main, "use kit.m.{W}\nprint(W(1).v)\n");
    let s = Session::open(snapshot);
    let said: Vec<String> = (s.diagnostics(&m, Layer::Program).iter())
        .map(|d| d.message.clone())
        .collect();
    let built = s.diagnostics(&main, Layer::Program);
    std::fs::remove_dir_all(&dir).unwrap();
    let nope = said.iter().filter(|d| d.contains("no `nope` in scope"));
    assert_eq!(nope.count(), 1, "{said:?}");
    assert!(built.is_empty(), "{built:?}");
}

/// A library's group says the same, byte for byte, checked alone from its own file as under
/// either program that imports it (R11.2.6).
#[test]
fn a_library_group_says_the_same_alone_and_under_each_program() {
    use crate::facade::{Session, Snapshot, World};
    let dir = std::env::temp_dir().join(format!("cpl-lib-same-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("kit")).unwrap();
    std::fs::write(dir.join("cp.toml"), "[libs]\nkit = \"kit\"\n").unwrap();
    let n = "pub fn twice(x: Int) -> Int = x * 2\n\npub fn lost() -> Int = gone + 1\n";
    let m = "use kit.n.{twice}\n\npub struct W:\n    pub v: Int\n\npub fn quad(x: Int) -> Int = twice(twice(x))\n\nimpl Show for W:\n    fn write_to(self, mut out: Str, sep: ?Str):\n        out.append(nope)\n";
    std::fs::write(dir.join("kit/n.cp"), n).unwrap();
    std::fs::write(dir.join("kit/m.cp"), m).unwrap();
    let file = dir.join("kit/m.cp").display().to_string();
    let s = Session::open(Snapshot::new(World::Disk).with_file(&file, m));
    let alone: Vec<String> = (s
        .library_diagnostics(&file)
        .expect("a library module")
        .iter())
    .map(|d| d.to_string())
    .collect();
    let under = |src: &str| {
        let (db, root) = super::alone(src, &Roots::from(&dir));
        let libs = db.get::<crate::groups::LibModules>(&root).unwrap();
        let c = libs
            .iter()
            .position(|l| l == "kit.m")
            .expect("kit.m is read");
        let key = (crate::groups::GroupKey::lib(root, c), None, Checks::CHECKED);
        let crate::linked::Shared(got) = db.get::<crate::groups::GroupBodies>(&key).unwrap();
        (got.iter()
            .flat_map(|(_, ds)| ds.iter().map(|d| d.to_string())))
        .collect::<Vec<_>>()
    };
    let one = under("use kit.m.{W}\nprint(W(1).v)\n");
    let two = under("use kit.n.{twice}\nuse kit.m.{quad}\nprint(quad(twice(1)))\n");
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(
        alone.iter().any(|d| d.contains("no `nope` in scope")),
        "{alone:?}"
    );
    assert!(
        !alone.iter().any(|d| d.contains("gone")),
        "kit.n's error is its group's: {alone:?}"
    );
    assert_eq!(alone, one);
    assert_eq!(alone, two);
}
