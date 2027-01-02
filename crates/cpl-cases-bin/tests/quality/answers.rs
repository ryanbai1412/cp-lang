//! Check the particular question at a cursor, not just whether a popup exists.
use super::*;
use cpl_api::{CardMembers, Signature, SignatureHelp};

fn control(ws: &mut Workspace, file: &FileId, marked: &str) -> u32 {
    let (before, after) = marked.split_once('‸').expect("one cursor");
    assert!(!after.contains('‸'));
    let ds = check(ws, file, &format!("{before}{after}"));
    assert!(
        !ds.iter().any(|d| d.severity == Severity::Error),
        "{marked}: {ds:?}"
    );
    before.len() as u32
}

fn parameter(sig: &Signature, index: u32) -> &str {
    sig.params[index as usize].text(&sig.label).trim()
}

fn offers_sort(help: &SignatureHelp) -> bool {
    ["by:", "cmp:"].iter().all(|name| {
        help.signatures.iter().any(|sig| {
            sig.params
                .iter()
                .any(|p| p.text(&sig.label).trim().starts_with(name))
        })
    })
}

fn signatures(ws: &mut Workspace, score: &mut Score) {
    const TREE: &str = "domain V = 0..2
let adj: [V]List<V> = [[1], [0]]
let t = Rooted(adj, root: 0)
let sizes = t.reroot(
    +,
    lift: ‸(x: Int, _, _) => x,
    finish: (s, v) => s + 1,
)
";
    let file = FileId::new("signature.cp");
    for (name, marked, label) in [
        ("sort", "var a = [2, 1]\na.sort(‸)\n", ""),
        ("sort-by", "var a = [2, 1]\na.sort(by: ‸x => -x)\n", "by:"),
        (
            "sort-cmp",
            "var a = [2, 1]\na.sort(cmp: ‸(x, y) => x < y)\n",
            "cmp:",
        ),
        (
            "scan",
            "let a = [3, 1, 4]\nlet p = a.scan(+, from: ‸None)\n",
            "from:",
        ),
        ("reroot", TREE, "lift:"),
    ] {
        let at = control(ws, &file, marked);
        for state in ["full", "prefix"] {
            if state == "prefix" {
                check(ws, &file, &marked[..at as usize]);
            }
            let id = format!("{name}/{state}");
            let help = ws.snapshot().file(&file).unwrap().signature_at(at).unwrap();
            let active = help
                .as_ref()
                .map(|h| &h.signatures[h.active_signature as usize]);
            let param = active.and_then(|s| s.active_param.map(|p| parameter(s, p)));
            let detail = || {
                format!(
                    "active: {param:?}, choices: {:?}",
                    help.as_ref().map(|h| h
                        .signatures
                        .iter()
                        .map(|s| &s.label)
                        .collect::<Vec<_>>())
                )
            };
            score.record("signature", &id, active.is_some(), detail);
            if !label.is_empty() {
                score.record(
                    "active-label",
                    &id,
                    param.is_some_and(|p| p.starts_with(label)),
                    detail,
                );
            }
            match name {
                "sort" => score.record(
                    "sort-options",
                    &id,
                    help.as_ref().is_some_and(offers_sort),
                    detail,
                ),
                "scan" => {
                    let docs = active.and_then(|s| s.docs.as_deref()).unwrap_or_default();
                    let explains =
                        docs.contains("from") && docs.contains("None") && docs.contains("identity");
                    score.record("scan-identity", &id, explains, || format!("{docs:?}"));
                }
                "reroot" => score.record(
                    "lift-callback",
                    &id,
                    param.is_some_and(|p| {
                        matches!(
                            p.split('=').next().unwrap().trim(),
                            "lift: (T, V, V) -> U" | "lift: (Int, V, V) -> Int"
                        )
                    }),
                    detail,
                ),
                _ => (),
            }
        }
    }
}

fn element_first(head: &str, element: &str) -> bool {
    head.split(['<', '>', ' ', ':', ',', '(', ')', '\n'])
        .take_while(|&word| !matches!(word, "Mapped" | "Filtered"))
        .any(|word| word == element)
}

#[test]
fn an_adapter_type_alone_does_not_explain_the_element() {
    assert!(!element_first("Mapped<List<Int>, Int, Bool>", "Bool"));
    assert!(!element_first("Filtered<List<Bool>, Bool>", "Bool"));
    assert!(!element_first("Boolish", "Bool"));
    assert!(element_first(
        "Seq<Bool> (Mapped<List<Int>, Int, Bool>)",
        "Bool"
    ));
}

fn explains_key_evaluation(docs: &str) -> bool {
    let text = docs
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    text.split(['.', ';']).any(|sentence| {
        (sentence.contains("key") || sentence.contains("`by`"))
            && (sentence.contains("cached") || sentence.contains("once per element"))
    })
}

#[test]
fn comparison_cost_is_not_a_key_evaluation_count() {
    assert!(!explains_key_evaluation(
        "Sort by key. O(n log n) comparisons."
    ));
    assert!(!explains_key_evaluation(
        "Keys stay in order. Results are cached."
    ));
    assert!(explains_key_evaluation("Calls `by` once per\nelement."));
}

fn hovers(ws: &mut Workspace, score: &mut Score) {
    let file = FileId::new("hover.cp");
    const GRAPH: &str = "domain V = 0..2
domain E = 0..1
let es: [E](u: V, v: V, w: Int) = [(u: 0, v: 1, w: 4)]
let p = dijkstra(Graph.directed(es), from: [(V(0), 0)])
debug(p.dist[1])
";
    let dijkstra = GRAPH.replace("dijkstra", "‸dijkstra");
    let dist = GRAPH.replace("dist", "‸dist");
    let rows =
        "let rows = [(x: 1, y: true), (x: 0, y: false)]\nlet ordered = rows.sorted(by: p => p.x)\n";
    let pipeline = "let xs = [1, 2, 3]
let ‸it = xs.map(i => i + 1).filter(x => x > 1).map(x => x == 2)
print(it.count())
";
    for (id, marked) in [
        ("max", "let n = ‸max(3, 1)\n"),
        ("sorted", &rows.replace("ordered", "‸ordered")),
        ("sort-key", &rows.replace("sorted", "‸sorted")),
        ("pipeline", pipeline),
        ("dijkstra", &dijkstra),
        ("dist", &dist),
        (
            "adjacent",
            "let a = [1, 3, 5]\nprint(a.‸adjacent.map((x, y) => y - x).sum())\n",
        ),
    ] {
        let at = control(ws, &file, marked);
        let hover = ws.snapshot().file(&file).unwrap().hover(at).unwrap();
        let h = hover.as_ref();
        let title = h.map_or("", |h| h.title.as_str());
        let ty = h.and_then(|h| h.ty.as_deref()).unwrap_or_default();
        let docs = h.and_then(|h| h.docs.as_deref()).unwrap_or_default();
        let card = h.and_then(|h| h.card.as_ref());
        let members = card.and_then(|c| c.members.as_ref());
        let detail = || format!("{title}: {ty}");
        score.record(
            "hover-target",
            id,
            h.is_some_and(|h| h.range.start == at && h.range.end > at),
            detail,
        );
        if matches!(id, "dist" | "adjacent" | "sort-key") {
            let cost = card.is_some_and(|c| {
                c.facts
                    .iter()
                    .any(|f| f.label.eq_ignore_ascii_case("cost") && !f.text.trim().is_empty())
            });
            score.record("access-cost", id, cost, detail);
        }
        match id {
            "max" => score.record(
                "instantiated",
                id,
                ty.split(", ").any(|t| t == "T = Int")
                    && !ty.contains("T0")
                    && !title.contains("T0"),
                detail,
            ),
            "sorted" => score.record("row-element", id, ty == "List<(x: Int, y: Bool)>", detail),
            "pipeline" => score.record(
                "element-first",
                id,
                element_first(&format!("{title} {ty}"), "Bool"),
                detail,
            ),
            "sort-key" => {
                score.record("access-form", id, title.contains("fn sorted"), detail);
                score.record("key-evaluation", id, explains_key_evaluation(docs), detail);
            }
            "dist" => {
                score.record(
                    "access-form",
                    id,
                    matches!(members, Some(CardMembers::Field)),
                    detail,
                );
                score.record(
                    "instantiated",
                    id,
                    title.ends_with("[V]?Int")
                        || ty == "[V]?Int"
                        || ty.split(", ").any(|t| t == "W = Int"),
                    detail,
                );
            }
            "adjacent" => score.record(
                "access-form",
                id,
                title.contains("@get") || title.contains("getter"),
                detail,
            ),
            "dijkstra" => {
                for name in ["dist", "back"] {
                    let described = matches!(members, Some(CardMembers::Returns(fields))
                        if fields.rows.iter().any(|r| r.name == name && r.ty.starts_with("[V]?")
                            && (name != "dist" || r.ty == "[V]?Int")
                            && r.text.as_deref().is_some_and(|t| t.contains("None"))));
                    score.record("result-field", &format!("{id}/{name}"), described, detail);
                }
                score.record(
                    "example",
                    id,
                    card.is_some_and(|c| c.examples.iter().any(|x| x.contains("dijkstra("))),
                    detail,
                );
                score.record(
                    "alternatives",
                    id,
                    card.is_some_and(|c| {
                        c.related.iter().any(|r| {
                            r.name == "bfs"
                                && r.why.as_deref().is_some_and(|s| !s.trim().is_empty())
                        })
                    }),
                    detail,
                );
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn cursor_answers_address_the_reported_question() {
    let mut ws = Workspace::closed_warm();
    let mut score = Score::default();
    signatures(&mut ws, &mut score);
    hovers(&mut ws, &mut score);
    score.finish("answers");
}
