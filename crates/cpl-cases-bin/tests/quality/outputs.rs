//! Record weak signals separately from assertions. An empty hover on a
//! keyword, for example, is not a failure until there is a rule for it.
use super::*;
use cpl_syntax::{NodeKind, SyntaxToken, TokenKind};
use std::fmt::Write;

fn readable(text: &str) -> bool {
    !text.contains("<error>") && !text.contains('\0') && !text.contains("E9999")
}

fn valid(text: &str, span: Span) -> bool {
    text.get(span.start as usize..span.end as usize).is_some()
}

fn docs(rows: &mut String, parent: &str, items: &[cpl_api::DocItem]) {
    for item in items.iter().filter(|i| i.public) {
        let name = format!("{parent}.{}", item.name);
        let id = format!("{name}:{}", item.line);
        assert!(
            !item.signature.trim().is_empty() && readable(&item.signature) && readable(&item.doc),
            "{id}"
        );
        let signal = if item.summary.trim().is_empty() {
            "no-summary"
        } else {
            "ok"
        };
        writeln!(rows, "std:{id}\tdeclaration\tdocs\t{signal}\t{}", item.kind).unwrap();
        docs(rows, &name, &item.members);
    }
}

fn role(t: &SyntaxToken) -> (NodeKind, &'static str) {
    let parent = t.parent();
    let kind = parent.kind();
    if kind == NodeKind::Name {
        return (parent.parent().unwrap().kind(), "declaration");
    }
    let role = if t.kind().spelling().is_some() || t.kind() == TokenKind::Word {
        "keyword"
    } else if matches!(
        kind,
        NodeKind::PathType | NodeKind::RangeType | NodeKind::ArrayType
    ) {
        "type"
    } else if kind == NodeKind::FieldExpr {
        "flow"
    } else if matches!(
        kind,
        NodeKind::BinExpr | NodeKind::CompareExpr | NodeKind::PrefixExpr | NodeKind::RangeExpr
    ) {
        "operator"
    } else {
        "use"
    };
    (kind, role)
}

fn probe(ws: &mut Workspace, rows: &mut String, score: &mut Score, name: &str, src: &str) {
    let file = FileId::new("probe.cp");
    let errors = check(ws, &file, src);
    assert!(
        errors.iter().all(|d| d.severity != Severity::Error),
        "{name}: {errors:?}"
    );
    let snap = ws.snapshot();
    let api = snap.file(&file).unwrap();
    let mut typing = Workspace::closed_warm();
    let tree = cpl_syntax::parse(src);
    for t in tree.root.tokens() {
        let token = t.kind();
        if token.is_trivia() || t.text().trim().is_empty() {
            continue;
        }
        let (kind, role) = role(&t);
        let span = t.span();
        let id = format!("{name}:{}", span.start);
        let mut record = |surface: &str, signal: &str| {
            for feature in [format!("node:{kind:?}"), format!("token:{token:?}")] {
                writeln!(rows, "{feature}\t{role}\t{surface}\t{signal}\t{id}").unwrap();
            }
        };
        let hover = api.hover(span.start).unwrap();
        let signal = match &hover {
            None => "empty",
            Some(h) => {
                assert!(
                    valid(src, h.range) && !h.title.trim().is_empty(),
                    "{id}: {h:?}"
                );
                assert!(
                    [Some(&h.title), h.ty.as_ref(), h.docs.as_ref()]
                        .into_iter()
                        .flatten()
                        .chain(&h.notes)
                        .all(|s| readable(s)),
                    "{id}: {h:?}"
                );
                if h.title.trim() == t.text()
                    && h.ty.is_none()
                    && h.docs.is_none()
                    && h.card.is_none()
                    && h.notes.is_empty()
                {
                    "echo"
                } else {
                    "ok"
                }
            }
        };
        if token == TokenKind::Ident {
            score.record("informative-name", &id, signal == "ok", || {
                format!("{kind:?}: {}: {signal}", t.text())
            });
        }
        let mut signal = signal;
        if kind == NodeKind::DomainDecl && role == "declaration" {
            let title = hover.as_ref().map_or("", |h| &h.title);
            score.record("domain-bounds", &id, title.contains(".."), || title.into());
            let guide = hover
                .as_ref()
                .and_then(|h| h.docs.as_deref())
                .unwrap_or_default();
            let explains = guide.contains("index") || guide.contains("bounds");
            score.record("domain-index-guide", &id, explains, || {
                format!("{title}: {guide}")
            });
            if signal == "ok" && (!explains || !title.contains("..")) {
                signal = "missing-domain-context";
            }
        }
        record("hover", signal);
        if token == TokenKind::Dot {
            // A complete field access is not a completion hole. Replay the
            // prefix up to the dot before asking what should follow it.
            let prefix = &src[..span.end as usize];
            typing.apply(vec![Change::SetText {
                file: file.clone(),
                text: prefix.into(),
            }]);
            let list = typing
                .snapshot()
                .file(&file)
                .unwrap()
                .complete(span.end)
                .unwrap();
            for (i, item) in list.items.iter().enumerate() {
                let (range, insert) = &item.insert;
                assert_eq!(item.sort as usize, i, "{id}");
                assert!(
                    valid(src, *range) && range.end == span.end && !insert.is_empty(),
                    "{id}: {item:?}"
                );
                assert!(
                    !item.label.trim().is_empty()
                        && [
                            Some(&item.label),
                            Some(&item.detail),
                            item.head.as_ref(),
                            item.gives.as_ref(),
                            item.docs.as_ref()
                        ]
                        .into_iter()
                        .flatten()
                        .all(|s| readable(s)),
                    "{id}: {item:?}"
                );
            }
            let tail = &src[span.end as usize..];
            let wanted = tail
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .next()
                .unwrap();
            if !wanted.is_empty() {
                let hit = list.items.iter().take(5).any(|item| item.label == wanted);
                score.record("member-top-five", &id, hit, || {
                    format!(
                        "{wanted}: {:?}",
                        list.items.iter().position(|it| it.label == wanted)
                    )
                });
                if let Some(item) = list.items.iter().find(|it| it.label == wanted) {
                    let (range, replacement) = &item.insert;
                    let mut accepted = prefix.to_owned();
                    accepted.replace_range(range.start as usize..range.end as usize, replacement);
                    assert_eq!(accepted, format!("{prefix}{wanted}"), "accept {id}");
                }
                record("completion", if hit { "ok" } else { "not-top-five" });
            }
        }
        if token == TokenKind::LParen && kind == NodeKind::ArgList {
            let help = api.signature_at(span.end).unwrap();
            if let Some(h) = &help {
                assert!((h.active_signature as usize) < h.signatures.len(), "{id}");
                for sig in &h.signatures {
                    assert!(
                        !sig.label.trim().is_empty()
                            && readable(&sig.label)
                            && sig.docs.as_deref().is_none_or(readable),
                        "{id}"
                    );
                    assert!(
                        sig.params.iter().all(|p| valid(&sig.label, *p))
                            && sig
                                .active_param
                                .is_none_or(|p| (p as usize) < sig.params.len()),
                        "{id}: {sig:?}"
                    );
                }
            }
            record("signature", if help.is_some() { "ok" } else { "empty" });
            score.record("signature-shown", &id, help.is_some(), || {
                src.lines().next().unwrap().into()
            });
        }
    }
}

#[test]
fn answer_slots_reject_internal_text_and_invalid_offsets() {
    assert!(!readable("Monoid<<error>>"));
    assert!(!readable("internal E9999"));
    assert!(!valid("é", Span::new(0, 1)));
    assert!(!valid("x", Span::new(1, 2)));
    assert!(valid("é", Span::new(0, 2)));
}

#[test]
fn editor_and_std_output_inventory() {
    let mut ws = Workspace::closed_warm();
    let mut rows = String::from("feature\trole\tsurface\tsignal\tprobe\n");
    let mut score = Score::default();
    for module in ws.snapshot().std_docs().unwrap().unwrap() {
        docs(&mut rows, &module.name, &module.items);
    }
    for name in ["ccc20s1", "cf1984e", "atcoder_dp_e"] {
        let file = std::fs::read_to_string(repo().join(format!("corpus/problems/{name}/port.cp")))
            .unwrap();
        probe(&mut ws, &mut rows, &mut score, name, &file);
    }
    probe(
        &mut ws,
        &mut rows,
        &mut score,
        "domain",
        "let n: Int = read()\ndomain V = 0..n\nlet xs: [V]Int = read()\nfor v in V: print(xs[v])\n",
    );
    probe(
        &mut ws,
        &mut rows,
        &mut score,
        "pipeline",
        "let xs = [1, 2, 3]\nlet it = xs.map(i => i + 1).filter(x => x > 1)\nprint(it.sum())\n",
    );
    let out = repo().join("target/quality");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("observations.tsv"), rows).unwrap();
    score.finish("outputs");
}
