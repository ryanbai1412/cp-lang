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
        &Std::read(),
        src,
        &Roots::from(&dir),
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

/// The modules std's own layer declares are std's, whatever else loads beside them: a `use`
/// fix offers a std module that exports a name, never a library's or the program's.
#[test]
fn std_modules_are_those_of_std_layer() {
    use cpl_next_decls::views::Names;
    let dir = std::env::temp_dir().join(format!("cpl-of-std-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("kit")).unwrap();
    std::fs::write(dir.join("cp.toml"), "[libs]\nkit = \"kit\"\n").unwrap();
    std::fs::write(dir.join("kit/m.cp"), "pub fn one() -> Int = 1\n").unwrap();
    let std = Std::read();
    let (db, root) = alone(
        &std,
        "use kit.m.{one}\npub fn two() -> Int = 2\nprint(one())\n",
        &Roots::from(&dir),
    );
    std::fs::remove_dir_all(&dir).unwrap();
    let loaded = modules::load(&db, &std, &root);
    let d = decls::collect(std.decls(), &loaded.modules, &loaded.seen, &loaded.prelude);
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
            &Std::read(),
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
    let lib = "use std.list.{Str}\nuse std.show.{Show}\npub struct W:\n    pub v: Int\n\nimpl Show for W:\n    fn write_to(self, mut out: Str, sep: ?Str):\n        out.append(nope)\n";
    std::fs::write(dir.join("kit/m.cp"), lib).unwrap();
    let run = |src: &str| {
        compile(
            &Std::read(),
            src,
            &Roots::from(&dir),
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
        ds.iter().any(|d| d.contains("unknown name `nope`")),
        "{ds:?}"
    );
    let c = unreached.expect("an untyped body it never reaches leaves it clean");
    assert_eq!(c.run("").output, "1\n");
}

/// No std privilege (§11.6): a std module that fills no role, copied under a `[libs]` path,
/// checks and runs each of its cases as std's own does, given by `use` the names the prelude
/// gives.
#[test]
fn a_std_module_copied_into_a_library_behaves_as_std() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let std = Std::read();
    let prelude = std::fs::read_to_string(root.join("std/prelude.cp")).unwrap();
    let dir = std::env::temp_dir().join(format!("cpl-no-privilege-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("kit")).unwrap();
    std::fs::write(dir.join("cp.toml"), "[libs]\nkit = \"kit\"\n").unwrap();
    let said = |src: &str, roots: &Roots| -> String {
        let shown = match compile(&std, src, roots, false, None, Checks::CHECKED) {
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
}

/// Modules of one library may use each other, and what they declare does not depend on which
/// the program names first (R11.2.2): a cyclic pair loaded in both orders gives the same decls.
#[test]
fn a_cyclic_pair_gives_the_same_decls_in_either_order() {
    let dir = std::env::temp_dir().join(format!("cpl-cyclic-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("kit")).unwrap();
    std::fs::write(dir.join("cp.toml"), "[libs]\nkit = \"kit\"\n").unwrap();
    let a = "use kit.b.{Pt, inc}\npub fn three() -> Int = inc(2)\npub fn two() -> Int = 2\n\
             pub fn origin() -> Pt = Pt(x: 0, y: 0)\n";
    let b = "use kit.a.{two}\npub struct Pt(pub x: Int, pub y: Int)\n\
             pub fn inc(x: Int) -> Int = x + 1\npub fn four() -> Int = two() + two()\n";
    std::fs::write(dir.join("kit/a.cp"), a).unwrap();
    std::fs::write(dir.join("kit/b.cp"), b).unwrap();
    let std = Std::read();
    let decls = |src: &str| {
        let (db, root) = alone(&std, src, &Roots::from(&dir));
        let loaded = modules::load(&db, &std, &root);
        let d = decls::collect(std.decls(), &loaded.modules, &loaded.seen, &loaded.prelude);
        let mut fns: Vec<String> = (d.fns.iter())
            .filter(|f| d.module_names[f.module.0].starts_with("kit."))
            .map(|f| {
                format!(
                    "{}.{} {}",
                    d.module_names[f.module.0],
                    f.name,
                    f.params.len()
                )
            })
            .collect();
        fns.sort();
        let mut structs: Vec<String> = (d.structs.iter())
            .filter(|s| d.module_names[s.module.0].starts_with("kit."))
            .map(|s| {
                format!(
                    "{}.{} {}",
                    d.module_names[s.module.0],
                    s.name,
                    s.fields.len()
                )
            })
            .collect();
        structs.sort();
        let errors: Vec<String> = (loaded.errors.iter().chain(&d.errors))
            .map(|e| format!("{e:?}"))
            .collect();
        (fns, structs, errors)
    };
    let one = decls("use kit.a.{three, origin}\nuse kit.b.{four}\nprint(three(), four(), origin() == origin())\n");
    let other = decls("use kit.b.{four}\nuse kit.a.{three, origin}\nprint(three(), four(), origin() == origin())\n");
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(one, other);
    assert!(one.2.is_empty(), "{:?}", one.2);
    assert!(one.0.contains(&"kit.b.inc 1".to_string()), "{:?}", one.0);
}
