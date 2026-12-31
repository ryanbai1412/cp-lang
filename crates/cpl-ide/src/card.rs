//! A doc as a hover card's parts (handbook/design/ux/editor-hover.md): the summary, what to
//! pass for each parameter, the examples, the facts and the related items, each apart so a
//! client lays them out as labelled sections. `plain::hover` is the same doc as one text.
use cpl_driver::host;
use cpl_syntax::ast::{self, AstNode};
use cpl_syntax::doc::DocText;

/// The parts of a card under its head; the head is the hover's title and type.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Card {
    /// The doc's `short:` line: what tells the item from its neighbours, for a row.
    pub short: Option<String>,
    /// The doc's first paragraph: what the item is.
    pub summary: Option<String>,
    /// The paragraphs after it.
    pub more: Option<String>,
    /// Each parameter a call writes, in the head's order; `self` is not one.
    pub params: Vec<CardParam>,
    /// Each example as code, a claimed value as a trailing `// value`.
    pub examples: Vec<String>,
    /// `cost`, `empty`, `traps`, `ties` and `order`, those the doc states, in that order.
    pub facts: Vec<Fact>,
    pub related: Vec<Related>,
    pub members: Option<CardMembers>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CardMembers {
    Field,
    Fields(CardFields),
    Returns(CardFields),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardFields {
    pub owner: host::ItemPath,
    pub args: Vec<String>,
    pub rows: Vec<CardField>,
    pub methods: Vec<CardMethod>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardMethod {
    pub name: String,
    pub params: Vec<String>,
    pub cost: Option<String>,
    pub text: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardField {
    pub name: String,
    pub ty: String,
    pub text: Option<String>,
}

fn gloss(d: &DocText) -> Option<String> {
    let text = d
        .short
        .as_deref()
        .or_else(|| d.prose.split("\n\n").next())?;
    (!text.is_empty()).then(|| crate::plain::links(text))
}

/// Hover and completion share the declaration chosen by resolution, not a lookup by name.
pub fn shown_card(shown: &host::Shown) -> Option<Card> {
    let doc = card(&shown.title, shown.docs.as_deref());
    let fields = |f: &host::Fields| CardFields {
        owner: f.owner.clone(),
        args: f.args.clone(),
        methods: f
            .methods
            .iter()
            .map(|m| {
                let d = DocText::parse(m.docs.as_deref().unwrap_or(""));
                CardMethod {
                    name: m.name.clone(),
                    params: m.params.clone(),
                    text: gloss(&d),
                    cost: d.facts.cost,
                }
            })
            .collect(),
        rows: f
            .rows
            .iter()
            .map(|row| CardField {
                name: row.name.clone(),
                ty: row.ty.clone(),
                text: row
                    .docs
                    .as_deref()
                    .and_then(|raw| gloss(&DocText::parse(raw))),
            })
            .collect(),
    };
    let members = match &shown.members {
        host::Members::None => return doc,
        host::Members::Field => CardMembers::Field,
        host::Members::Fields(f) => CardMembers::Fields(fields(f)),
        host::Members::Returns(f) => CardMembers::Returns(fields(f)),
    };
    Some(Card {
        members: Some(members),
        ..doc.unwrap_or_default()
    })
}

/// One parameter: its name, type and default as the head writes them, and the doc's
/// `param name:` line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardParam {
    pub name: String,
    pub ty: Option<String>,
    pub default: Option<String>,
    pub text: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fact {
    pub label: String,
    pub text: String,
}

/// A `see:` entry: the name and the case it is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Related {
    pub name: String,
    pub why: Option<String>,
}

/// The most examples a card carries; the reference entry has the rest.
const EXAMPLES: usize = 3;

/// The card of an item whose head on one line is `title` and whose doc comment is `docs`:
/// none when neither a doc nor a parameter gives it a part. Text keeps its math as written
/// (`\( O(n) \)`), which a client renders; an intra-doc link is the code it names.
pub fn card(title: &str, docs: Option<&str>) -> Option<Card> {
    let d = DocText::separate_examples(docs.unwrap_or(""));
    let text = |s: &str| crate::plain::links(s);
    let mut paragraphs = d
        .prose
        .split("\n\n")
        .map(str::trim)
        .filter(|p| !p.is_empty());
    let summary = paragraphs.next().map(text);
    let more: Vec<String> = paragraphs.map(text).collect();
    let f = &d.facts;
    let facts = [
        ("cost", &f.cost),
        ("empty", &f.empty),
        ("traps", &f.traps),
        ("ties", &f.ties),
        ("order", &f.order),
    ];
    let card = Card {
        members: None,
        short: d.short.as_deref().map(text),
        summary,
        more: (!more.is_empty()).then(|| more.join("\n\n")),
        params: params(title, &d),
        examples: (d.examples.iter())
            .filter(|e| e.code.is_some())
            .take(EXAMPLES)
            .map(example)
            .collect(),
        facts: (facts.iter())
            .filter_map(|(label, v)| {
                Some(Fact {
                    label: label.to_string(),
                    text: text(v.as_deref()?),
                })
            })
            .collect(),
        related: (d.see.iter())
            .map(|s| Related {
                name: s.name.clone(),
                why: s.why.as_deref().map(text),
            })
            .collect(),
    };
    (card != Card::default()).then_some(card)
}

/// An example as a card shows it: a block as written; a line as its statements, the last
/// with the value it claims.
fn example(e: &cpl_syntax::doc::Example) -> String {
    if e.block {
        return e.code.clone().unwrap_or_default();
    }
    let (mut lines, expr, value) = e.claim();
    lines.push(match value {
        Some(v) => format!("{expr}  // {v}"),
        None => expr,
    });
    lines.join("\n")
}

/// The parameters `title` writes, each with what the doc says to pass. A head that is no
/// fn's has the doc's `param` lines alone.
fn params(title: &str, d: &DocText) -> Vec<CardParam> {
    let told = |name: &str| {
        (d.params.iter())
            .find(|(n, _)| n == name)
            .map(|(_, t)| crate::plain::links(t))
    };
    let root = cpl_syntax::tree(title);
    let Some(f) = root.descendants().find_map(ast::FnDecl::cast) else {
        return (d.params.iter())
            .map(|(name, t)| CardParam {
                name: name.clone(),
                ty: None,
                default: None,
                text: Some(crate::plain::links(t)),
            })
            .collect();
    };
    let written = |span: cpl_diag::Span| {
        (title.get(span.start as usize..span.end as usize)).map(|s| s.trim().to_string())
    };
    (f.params().iter())
        .flat_map(|list| list.params())
        .filter(|p| !p.is_self())
        .filter_map(|p| {
            let name = p.name()?.text().to_string();
            Some(CardParam {
                text: told(&name),
                ty: p.ty().and_then(|t| written(t.syntax().span())),
                default: p.default().and_then(|e| written(e.syntax().span())),
                name,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str =
        "Shortest paths from `from`, by [`step`].\n\nLazy deletion: \\( O(m \\log m) \\).\n\n\
        short: weights at least 0\n\
        param g: any weighted graph\n\
        param from: the sources: `[(s, 0)]`\n\
        cost: \\( O((n + m) \\log m) \\)\n\
        empty: no sources reach nothing\n\
        example: `let r = go(g, [(0, 0)]); r[2] == Some(5)`\n\
        see: `bfs` (unweighted), `dial`";

    /// R-hover-card: each part of a doc is its own part of the card, a parameter with the
    /// type and default its head writes.
    #[test]
    fn a_doc_and_its_head_make_the_cards_parts() {
        let c = card(
            "fn go<G>(self, g: G, from: [(Int, Int)], step: Int = 1; hashed: Bool = false) -> Paths",
            Some(DOC),
        )
        .unwrap();
        assert_eq!(
            c.summary.as_deref(),
            Some("Shortest paths from `from`, by `step`.")
        );
        assert_eq!(c.short.as_deref(), Some("weights at least 0"));
        assert_eq!(
            c.more.as_deref(),
            Some("Lazy deletion: \\( O(m \\log m) \\).")
        );
        let p = |name: &str, ty: &str, default: Option<&str>, text: Option<&str>| CardParam {
            name: name.into(),
            ty: Some(ty.into()),
            default: default.map(Into::into),
            text: text.map(Into::into),
        };
        assert_eq!(
            c.params,
            vec![
                p("g", "G", None, Some("any weighted graph")),
                p(
                    "from",
                    "[(Int, Int)]",
                    None,
                    Some("the sources: `[(s, 0)]`")
                ),
                p("step", "Int", Some("1"), None),
                p("hashed", "Bool", Some("false"), None),
            ]
        );
        assert_eq!(
            c.examples,
            vec!["let r = go(g, [(0, 0)])\nr[2]  // Some(5)"]
        );
        let facts: Vec<_> = c.facts.iter().map(|f| (&*f.label, &*f.text)).collect();
        assert_eq!(
            facts,
            vec![
                ("cost", "\\( O((n + m) \\log m) \\)"),
                ("empty", "no sources reach nothing")
            ]
        );
        let related: Vec<_> = (c.related.iter())
            .map(|r| (&*r.name, r.why.as_deref()))
            .collect();
        assert_eq!(related, vec![("bfs", Some("unweighted")), ("dial", None)]);
    }

    #[test]
    fn a_fenced_example_appears_as_code_only_once() {
        let doc = "Compute a sum.\n\n```cp\nlet xs = [1, 2]\n\nxs.sum() == 3\n```\n\nIn order.";
        let c = card("fn sum()", Some(doc)).unwrap();
        assert_eq!(c.summary.as_deref(), Some("Compute a sum."));
        assert_eq!(c.more.as_deref(), Some("In order."));
        assert_eq!(c.examples, ["let xs = [1, 2]\n\nxs.sum() == 3\n"]);
        assert!(DocText::parse(doc).prose.contains("```cp"));
    }

    /// A local has no doc and no parameters: no card. A struct's `param` lines stand alone.
    #[test]
    fn nothing_to_say_is_no_card_and_a_struct_keeps_its_param_lines() {
        assert_eq!(card("let x", None), None);
        assert_eq!(card("fn f() -> Int", None), None);
        let c = card("struct P", Some("A point.\n\nparam x: across")).unwrap();
        assert_eq!(c.params.len(), 1);
        assert_eq!(c.params[0].ty, None);
    }
}
