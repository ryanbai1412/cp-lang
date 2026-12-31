//! Every per-scope answer the front's queries fold from item signatures equals the one
//! collection made, for std and for every program that imports, nests modules or memoizes.
//! Each program is declared once for all the answers, and the programs are dealt to `PARTS`
//! tests that land runs side by side.
use crate::front::queries::Scope;
use cpl_items::decls::Decls;

type Check = fn(&crate::Db, &Scope, &Decls) -> Vec<String>;

const CHECKS: [(&str, Check); 6] = [
    ("views", super::scope_views::check),
    ("fn facts", super::fn_facts::differ),
    ("impls", super::impls::check),
    ("methods", super::methods::check),
    ("marks", super::marks::check),
    ("structs", super::struct_heads::check),
];

const PARTS: usize = 4;

fn differs(db: &crate::Db, scope: &Scope, d: &Decls) -> Vec<String> {
    (CHECKS.iter())
        .flat_map(|(what, check)| {
            check(db, scope, d)
                .into_iter()
                .map(move |e| format!("{what}: {e}"))
        })
        .collect()
}

fn holds(part: usize) {
    use crate::front::items::Source;
    use crate::linked::Declared;
    let db = crate::tests::warm();
    let root = cpl_base::ids::FileId::new(cpl_items::modules::PROGRAM);
    let (mut wrong, mut n) = (Vec::new(), 0);
    for p in super::scope_names::programs()
        .into_iter()
        .skip(part)
        .step_by(PARTS)
    {
        let src = std::fs::read_to_string(&p).unwrap();
        db.set::<Source>(root.clone(), src.into()).unwrap();
        let Ok(d) = db.get::<Declared>(&root) else {
            continue;
        };
        n += 1;
        let bad = differs(&db, &Scope::Program(root.clone()), &d.0);
        if !bad.is_empty() {
            wrong.push(format!("{}: {:?}", p.display(), &bad[..bad.len().min(3)]));
        }
    }
    assert!(n > 1000 / PARTS, "{n}");
    assert!(
        wrong.is_empty(),
        "{} differ:\n{}",
        wrong.len(),
        wrong[..wrong.len().min(5)].join("\n")
    );
}

#[test]
fn slow_std_answers_are_the_collected_ones() {
    let db = crate::tests::warm();
    let std = db.get::<crate::front::StdDecls>(&()).unwrap();
    let wrong = differs(&db, &Scope::Std, &std.0.d);
    assert!(wrong.is_empty(), "std: {:?}", &wrong[..wrong.len().min(5)]);
}

#[test]
fn slow_program_answers_are_the_collected_ones_0() {
    holds(0);
}

#[test]
fn slow_program_answers_are_the_collected_ones_1() {
    holds(1);
}

#[test]
fn slow_program_answers_are_the_collected_ones_2() {
    holds(2);
}

#[test]
fn slow_program_answers_are_the_collected_ones_3() {
    holds(3);
}
