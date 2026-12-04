//! The nesting cap (recovery.md R6) at and far past its depth, in every shape the syntax nests.

use crate::SyntaxNode;

/// The deepest node below `root`, walked without recursion.
fn depth(root: &SyntaxNode) -> usize {
    let mut stack = vec![(root.clone(), 1)];
    let mut deepest = 0;
    while let Some((n, d)) = stack.pop() {
        deepest = deepest.max(d);
        stack.extend(n.children().map(|c| (c, d + 1)));
    }
    deepest
}

/// How many diagnostics `src` gets, each asserted E0113, and its tree's depth.
fn too_deep(src: &str) -> (usize, usize) {
    let file = crate::parse(src);
    assert_eq!(file.root.text(), src, "lossless");
    for d in &file.diagnostics {
        let head = &src[..40.min(src.len())];
        assert_eq!(
            d.code,
            cpl_diag::codes::NESTED_TOO_DEEP,
            "{head}..: {}",
            d.message
        );
    }
    (file.diagnostics.len(), depth(&file.root))
}

#[test]
fn nesting_past_the_cap_is_one_error_and_a_tree_no_deeper_however_deep() {
    let cap = super::nest::MAX_NEST as usize;
    let parens = |n: usize| format!("let x = {}1{}\nprint(x)\n", "(".repeat(n), ")".repeat(n));
    // `let x = e` reads `e` one level in, so `cap - 1` parens is the deepest that fits.
    let fits = crate::parse(&parens(cap - 1));
    assert_eq!(fits.diagnostics, vec![], "{} parens fit", cap - 1);
    assert_eq!(too_deep(&parens(cap)).0, 1);
    let hostile = |n: usize| {
        [
            parens(n),
            format!("let x = {}1\n", "1 + ".repeat(n)),
            format!("let x = {}1\n", "-".repeat(n)),
            format!("let x = f{}\n", "()".repeat(n)),
            format!("let x = a{}\n", ".b".repeat(n)),
            format!("let x = {}1{}\n", "[".repeat(n), "]".repeat(n)),
            format!("let x = {}x => 1\n", "x => ".repeat(n)),
            format!("let x: {}Int{} = 0\n", "List<".repeat(n), ">".repeat(n)),
            format!("let {}x{} = 0\n", "(".repeat(n), ",)".repeat(n)),
            format!(
                "let x = {}1{}\n",
                "if a: (".repeat(n),
                ") else: 0".repeat(n)
            ),
            format!("if {}1 == 1: print(1)\nprint(2)\n", "1 + ".repeat(n)),
            format!(
                "let x = {}1\nprint(x)\n",
                "if a: 0 else: if b: 1 else: ".repeat(n)
            ),
        ]
    };
    for n in [1000, 100_000] {
        for src in hostile(n) {
            let (said, deep) = too_deep(&src);
            let head = &src[..40.min(src.len())];
            assert_eq!(said, 1, "{n} deep, {head}..: one diagnostic");
            assert!(deep <= 3 * cap, "{n} deep, {head}..: a tree {deep} deep");
        }
    }
    // Each outermost construct says it once.
    let two = format!("{}{}", parens(1000), parens(1000));
    assert_eq!(too_deep(&two).0, 2);
}
