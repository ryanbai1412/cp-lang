//! Link reads only declarations and lowered IR (step 4 of the checker-read deletion): by its
//! dependencies, by the types of its entry's inputs, and by where the facade takes each from.

const INPUTS: &str = include_str!("lib.rs");
const MANIFEST: &str = include_str!("../Cargo.toml");
const FACADE: [(&str, &str); 2] = [
    (
        "cpl-next/src/lib.rs",
        include_str!("../../cpl-next/src/lib.rs"),
    ),
    (
        "cpl-next/src/consts.rs",
        include_str!("../../cpl-next/src/consts.rs"),
    ),
];

/// Each `field: type` line of the block that starts at the first line containing `head`.
fn fields<'a>(src: &'a str, head: &str) -> Vec<&'a str> {
    let mut lines = src.lines().skip_while(|l| !l.contains(head)).skip(1);
    let mut out = Vec::new();
    for l in lines.by_ref() {
        let l = l.split("//").next().unwrap_or("").trim();
        if l.starts_with('}') {
            break;
        }
        if l.contains(':') {
            out.push(l);
        }
    }
    out
}

#[test]
fn link_depends_on_no_checker_or_lowering_crate() {
    let deps = MANIFEST.split("[dependencies]").nth(1).unwrap_or("");
    for dep in deps.lines().filter_map(|l| l.split('.').next()) {
        assert!(
            ["cpl-diag", "cpl-next-ir", "cpl-next-decls", ""].contains(&dep.trim()),
            "link depends on `{dep}`"
        );
    }
}

#[test]
fn link_inputs_are_lowered_ir_or_declaration_types() {
    let fields = fields(INPUTS, "pub struct Inputs<'a>");
    assert!(fields.len() >= 10, "{fields:?}");
    for f in fields {
        let ty = f.split_once(':').map_or("", |(_, t)| t);
        for word in [
            "Typed",
            "Whole",
            "Checked",
            "Answers",
            "cpl_next_check",
            "cpl_next_lower",
        ] {
            assert!(!ty.contains(word), "link's input `{f}` names `{word}`");
        }
    }
}

#[test]
fn the_facade_fills_link_inputs_from_lowered_ir_and_decls() {
    let mut seen = 0;
    for (path, src) in FACADE {
        for f in fields(src, "inst::Inputs {") {
            seen += 1;
            let from = f.split_once(':').map_or("", |(_, v)| v).trim();
            let checker = from.contains("whole") || from.contains(".t.") || from.starts_with("&t.");
            assert!(
                !checker,
                "{path}: link input `{f}` is filled from check's output"
            );
        }
    }
    assert!(seen >= 16, "found {seen} fields");
}

#[test]
fn a_global_is_its_lowered_type_and_its_declaration() {
    const IR: &str = include_str!("../../cpl-next-ir/src/ir.rs");
    const LOWER: &str = include_str!("../../cpl-next-lower/src/lib.rs");
    let names = |head| -> Vec<&str> {
        let fields = fields(IR, head);
        fields
            .into_iter()
            .filter_map(|f| f.trim_start_matches("pub ").split(':').next())
            .collect()
    };
    assert_eq!(names("pub struct GlobalDecl<"), ["ty", "row"]);
    assert_eq!(
        names("pub struct GlobalRow {"),
        ["name", "top", "mutable", "temp"]
    );
    // A top value's name and `var` are decls' by its item, not a copy of check's binding.
    let body = LOWER.split("fn global_decls(").nth(1).unwrap_or("");
    let body = body.split("\n}\n").next().unwrap_or("");
    assert!(
        body.contains("d.top_values(d.program)"),
        "lower's globals take no decls facts"
    );
    assert!(
        body.contains("mutable: v.mutable"),
        "a top value's `var` is not decls'"
    );
}
