//! Raw API edits, before any editor-specific bracket or snippet handling.
use super::*;

#[test]
fn completion_edits_reconstruct_the_intended_program() {
    let inverse = include_str!("../seeded/chain-range.cp").replace(".adjacent", ".‸rev.adjacent");
    let product = "struct Product()\nimpl Folds<Int> for Product:\n    fn acc_monoid(self) -> Monoid<Int> = Monoid<Int>(1, *)\n";
    let cases = [
        ("inverse", &inverse[..], "rev", ""),
        ("runs", "print(runs(\"aaab\").‸count())\n", "count", ""),
        (
            "optional",
            "let a: ?Int = None\nlet r = a?.‸abs\n",
            "abs",
            "",
        ),
        (
            "argument",
            "let a: ?Int = None\ndebug(a?.‸abs ?? 0)\n",
            "abs",
            "",
        ),
        (
            "left",
            "let a: ?Int = None\nlet n = 1\ndebug((a - n)?.‸abs ?? 0)\n",
            "abs",
            "",
        ),
        (
            "right",
            "let a = 1\nlet n: ?Int = None\ndebug((a - n)?.‸abs ?? 0)\n",
            "abs",
            "",
        ),
        ("maximum", "print(Int.‸MAX)\n", "MAX", ""),
        (
            "cuts",
            "domain I = 1..=4\nfor i in I.‸cuts: debug(i)\n",
            "cuts",
            "",
        ),
        (
            "subset",
            "domain K = 0..3\nfn test(a: Subset<K>, x: K) -> Bool = a.‸contains(x)\n",
            "contains",
            "",
        ),
        ("multitest", "@!‸multitest\nprint(1)\n", "multitest", ""),
        ("struct", "‸struct State:\n    swaps: Bool\n", "struct", ""),
        (
            "trait",
            &product.replace("impl Folds", "impl ‸Folds"),
            "Folds",
            "std.algebra.Folds",
        ),
        (
            "required",
            &format!(
                "use std.algebra.Folds\n{}",
                product.replace("fn acc_monoid", "fn ‸acc_monoid")
            ),
            "acc_monoid",
            "",
        ),
        (
            "unimported",
            "domain V = 0..3\nlet g: [V]List<V> = [[1], [0, 2], [1]]\ndebug(‸odd_cycle(g))\n",
            "odd_cycle",
            "std.graph.odd_cycle",
        ),
        (
            "single",
            "fn seed(x: ‸Rng) = debug(1)\n",
            "Rng",
            "std.rand.Rng",
        ),
        ("lambda", "print([1, 2].map(i => ‸i).sum())\n", "i", ""),
    ];
    let mut score = Score::default();
    let mut ws = Workspace::closed_warm();
    for (name, marked, want, import) in cases {
        probe(&mut ws, &mut score, name, marked, want, import);
    }
    score.finish("insertions");
}

fn probe(
    ws: &mut Workspace,
    score: &mut Score,
    name: &str,
    marked: &str,
    want: &str,
    import: &str,
) {
    let (left, right) = marked.split_once('‸').unwrap();
    let right = right.strip_prefix(want).unwrap();
    let header = if import.is_empty() {
        String::new()
    } else {
        format!("use {import}\n")
    };
    let intended = format!("{header}{left}{want}{right}");
    let end = header.len() + left.len() + want.len();
    let control = observe(&mut Workspace::closed_warm(), &intended, end);
    assert!(clean(&control), "invalid {name}: {control:?}");

    let trigger = if !import.is_empty() || want == "struct" {
        2
    } else {
        0
    };
    for (cut, _) in want.char_indices() {
        let prefix = &want[..cut];
        let mut frames = vec![("inside", want, right)];
        if cut >= trigger {
            frames.push(("prefix", prefix, right));
        }
        if cut == trigger {
            frames.push(("eof", prefix, ""));
        }
        for (shape, token, tail) in frames {
            let text = format!("{left}{token}{tail}");
            let at = left.len() + cut;
            let id = format!("{name}/{shape}/{cut}");
            let state = observe(ws, &text, at);
            assert_eq!(
                observe(&mut Workspace::closed_warm(), &text, at),
                state,
                "before {id}"
            );
            let items = &state.completions.items;
            let rank = items.iter().position(|c| c.label == want);
            // No obligation to offer a token already written in full.
            if shape != "inside" {
                score.record("offered", &id, rank.is_some(), || want.into());
            }
            let Some(rank) = rank else {
                continue;
            };
            let item = &items[rank];
            if shape != "inside" {
                score.record("top-five", &id, rank < 5, || format!("{want}: {rank}"));
            }
            let span = item.insert.0;
            assert!(span.start as usize <= at && at <= span.end as usize, "{id}");
            let mut edits = item.edits.clone();
            edits.push(item.insert.clone());
            let accepted = cpl_diag::splice(&text, edits).unwrap();
            let expected = if shape == "eof" {
                &intended[..end]
            } else {
                &intended
            };
            score.record("exact-edit", &id, accepted == expected, || {
                format!("{accepted:?}")
            });
            // A use line shifts the insertion, but not the suffix after it.
            assert!(item.edits.iter().all(|(s, _)| s.end <= span.start), "{id}");
            let cursor = accepted.len() - (text.len() - span.end as usize);
            let result = observe(ws, &accepted, cursor);
            if accepted == intended && cursor == end {
                assert_eq!(control, result, "accept {id}");
            } else {
                assert_eq!(
                    observe(&mut Workspace::closed_warm(), &accepted, cursor),
                    result,
                    "accept {id}"
                );
            }
            assert_eq!(state, observe(ws, &text, at), "undo {id}");
        }
    }
}
