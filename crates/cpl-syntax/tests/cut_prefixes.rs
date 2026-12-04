//! Every prefix of the foreign-syntax cases parses without panicking: an editor sends the file
//! cut at every keystroke, and the parser's recovery for other languages' spellings (ternaries,
//! loops, casts, lambdas, slices, header words) must hold on each cut.

use cpl_syntax::parse;

const CASES: &[&str] = &[
    include_str!("../../cpl-cases-bin/tests/check/scenarios/s22-c-signs.cp"),
    include_str!("../../cpl-cases-bin/tests/check/scenarios/s23-foreign-ternary.cp"),
    include_str!("../../cpl-cases-bin/tests/check/scenarios/s24-foreign-for.cp"),
    include_str!("../../cpl-cases-bin/tests/check/scenarios/s25-foreign-lambda-print.cp"),
    include_str!("../../cpl-cases-bin/tests/check/scenarios/s26-foreign-compare-slice.cp"),
    include_str!("../../cpl-cases-bin/tests/check/scenarios/s27-foreign-words.cp"),
    include_str!("../../cpl-cases-bin/tests/check/scenarios/s28-foreign-unpacking.cp"),
    include_str!("../../cpl-cases-bin/tests/check/scenarios/s29-foreign-type-args.cp"),
    include_str!("../../cpl-cases-bin/tests/check/scenarios/s30-foreign-type-spellings.cp"),
    include_str!("../../cpl-cases-bin/tests/check/scenarios/s31-foreign-literals.cp"),
    include_str!("../../cpl-cases-bin/tests/check/scenarios/s32-cpp-npos.cp"),
    include_str!("../../cpl-cases-bin/tests/check/scenarios/s33-python-format.cp"),
    include_str!("../../cpl-cases-bin/tests/check/scenarios/s34-python-split-read.cp"),
    include_str!("../../cpl-cases-bin/tests/check/scenarios/s35-c-declarations.cp"),
    include_str!("../../cpl-cases-bin/tests/habits/c_ternary.cp"),
    include_str!("../../cpl-cases-bin/tests/habits/c_ternary_2.cp"),
    include_str!("../../cpl-cases-bin/tests/habits/python_ternary.cp"),
    include_str!("../../cpl-cases-bin/tests/habits/changes.cp"),
    include_str!("../../cpl-cases-bin/tests/habits/c_address_2.cp"),
];

#[test]
fn a_ternary_cut_after_its_colon_parses() {
    for src in [
        "let x = c ? a :",
        "let x = c ? a : ",
        "let x = a if c else",
        "print(c ? a :)",
    ] {
        parse(src);
    }
}

#[test]
fn every_prefix_of_each_foreign_case_parses() {
    let mut panics = Vec::new();
    for case in CASES {
        let cuts = case.char_indices().map(|(i, _)| i).chain([case.len()]);
        for i in cuts {
            let cut = &case[..i];
            if std::panic::catch_unwind(|| parse(cut)).is_err() {
                panics.push(cut.lines().last().unwrap_or_default().to_string());
            }
        }
    }
    assert!(
        panics.is_empty(),
        "the parser panics on cuts ending in: {panics:#?}"
    );
}
