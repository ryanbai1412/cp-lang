//! Every per-scope answer the front's queries fold from item signatures equals the one
//! collection made, for std and for every program that imports, nests modules or memoizes.
//! Each program is declared once for all the answers, and the programs are dealt to `PARTS`
//! tests that land runs side by side. Each part checks std's rows under its first program; the
//! others ask only what a program can change (see [`Asked`]).
use crate::front::queries::Scope;
use cpl_items::decls::Decls;

type Check = fn(&crate::Db, &Scope, &Decls, &Asked) -> Vec<String>;

/// Which reads a check asks: all of them, or under `std` only what a program can change: its
/// own modules and rows, the rows it adds to std's items, and the names its modules see.
pub(super) struct Asked<'a> {
    pub std: Option<&'a Decls>,
}

impl Asked<'_> {
    pub const ALL: Asked<'static> = Asked { std: None };
    /// Whether a row std has (`has` of std's tables) is asked.
    pub fn row(&self, has: impl Fn(&Decls) -> bool) -> bool {
        self.std.is_none_or(|s| !has(s))
    }
    /// Whether module `m` is asked: a program's, or any when all are.
    pub fn module(&self, m: cpl_items::decls::ModId) -> bool {
        self.std.is_none_or(|s| m.0 >= s.module_names.len())
    }
}

const CHECKS: [(&str, Check); 6] = [
    ("views", super::scope_views::check),
    ("fn facts", super::fn_facts::differ),
    ("impls", |db, s, d, _| super::impls::check(db, s, d)),
    ("methods", |db, s, d, _| super::methods::check(db, s, d)),
    ("marks", |db, s, d, _| super::marks::check(db, s, d)),
    ("structs", |db, s, d, _| {
        super::struct_heads::check(db, s, d)
    }),
];

const PARTS: usize = 4;

fn differs(db: &crate::Db, scope: &Scope, d: &Decls, asked: &Asked) -> Vec<String> {
    (CHECKS.iter())
        .flat_map(|(what, check)| {
            check(db, scope, d, asked)
                .into_iter()
                .map(move |e| format!("{what}: {e}"))
        })
        .collect()
}

fn holds(part: usize) {
    use crate::front::items::Source;
    use crate::linked::Declared;
    let db = crate::tests::warm();
    let std = db.get::<crate::front::StdDecls>(&()).unwrap();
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
        let asked = Asked {
            std: (n > 0).then_some(&std.0.d),
        };
        n += 1;
        let bad = differs(&db, &Scope::Program(root.clone()), &d.0, &asked);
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
    let wrong = differs(&db, &Scope::Std, &std.0.d, &Asked::ALL);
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
