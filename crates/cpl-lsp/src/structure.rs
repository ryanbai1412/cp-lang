//! Answers on one document at the revision a request was queued at: `documentSymbol`,
//! `foldingRange` and `formatting` from its syntax, `codeAction` from its diagnostics' fixes,
//! `definition`, `hover`, `references`, `documentHighlight`, `completion` and `signatureHelp`
//! from its name index (lsp.md 6, 7, structure.md, resolution.md §5).
use crate::doc::{Doc, Encoding};
use cpl_api::{
    Answer, Completion, CompletionKind, DeclRef, Depth, Diagnostic, FileApi, FoldKind, Hover,
    OutlineItem, SignatureHelp, Style, SymbolKind, UseKind,
};
use cpl_json::{obj, Value};

const METHODS: [&str; 10] = [
    "textDocument/documentSymbol",
    "textDocument/foldingRange",
    "textDocument/formatting",
    "textDocument/codeAction",
    "textDocument/definition",
    "textDocument/hover",
    "textDocument/references",
    "textDocument/documentHighlight",
    "textDocument/completion",
    "textDocument/signatureHelp",
];

/// A request on one document, queued behind the edits before it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Ask {
    Symbols,
    Folds,
    Format,
    /// Quick fixes of the diagnostics touching `start..end`; none when the client's
    /// `context.only` leaves out `quickfix`.
    Actions {
        start: u32,
        end: u32,
        wanted: bool,
    },
    /// Where the declaration of the name at byte `at` writes its own name.
    Definition {
        at: u32,
    },
    /// What the name at byte `at` is.
    Hover {
        at: u32,
    },
    /// Every name in the document naming what the name at byte `at` names.
    References {
        at: u32,
        declaration: bool,
    },
    Highlights {
        at: u32,
    },
    /// What the cursor at byte `at` can take.
    Complete {
        at: u32,
    },
    /// The signature of the call whose argument list holds byte `at`.
    Signature {
        at: u32,
    },
}

/// Where an answer goes: the document, its encoding and the client's edit support.
pub(crate) struct At<'a> {
    pub(crate) uri: &'a str,
    pub(crate) doc: &'a Doc,
    pub(crate) enc: Encoding,
    pub(crate) versioned: bool,
}

impl Ask {
    pub(crate) fn named(method: &str) -> bool {
        METHODS.contains(&method)
    }

    /// The request `method` with `params` on `doc`; `None` when its range is not in `doc`.
    pub(crate) fn of(method: &str, params: &Value, doc: &Doc, enc: Encoding) -> Option<Ask> {
        Some(match METHODS.iter().position(|m| *m == method)? {
            0 => Ask::Symbols,
            1 => Ask::Folds,
            2 => Ask::Format,
            3 => {
                let start = doc.offset(params.at(&["range", "start"]), enc)?;
                let end = doc.offset(params.at(&["range", "end"]), enc)?;
                let only = params.at(&["context", "only"]).as_array();
                let quick = |k: &str| k.is_empty() || k == "quickfix";
                let wanted = only.is_none_or(|ks| ks.iter().filter_map(Value::as_str).any(quick));
                Ask::Actions {
                    start: start.min(end),
                    end: start.max(end),
                    wanted,
                }
            }
            4 => Ask::Definition {
                at: doc.offset(params.at(&["position"]), enc)?,
            },
            5 => Ask::Hover {
                at: doc.offset(params.at(&["position"]), enc)?,
            },
            6 => Ask::References {
                at: doc.offset(params.at(&["position"]), enc)?,
                declaration: params.at(&["context", "includeDeclaration"]).as_bool() == Some(true),
            },
            7 => Ask::Highlights {
                at: doc.offset(params.at(&["position"]), enc)?,
            },
            8 => Ask::Complete {
                at: doc.offset(params.at(&["position"]), enc)?,
            },
            _ => Ask::Signature {
                at: doc.offset(params.at(&["position"]), enc)?,
            },
        })
    }

    pub(crate) fn method(self) -> &'static str {
        match self {
            Ask::Symbols => METHODS[0],
            Ask::Folds => METHODS[1],
            Ask::Format => METHODS[2],
            Ask::Actions { .. } => METHODS[3],
            Ask::Definition { .. } => METHODS[4],
            Ask::Hover { .. } => METHODS[5],
            Ask::References { .. } => METHODS[6],
            Ask::Highlights { .. } => METHODS[7],
            Ask::Complete { .. } => METHODS[8],
            Ask::Signature { .. } => METHODS[9],
        }
    }

    /// The answer on `file` at the revision the request was queued at; positions come from
    /// that revision's text, which a later edit may have moved past.
    pub(crate) fn answer(self, file: &FileApi, to: &At) -> Answer<Value> {
        let (doc, enc) = (to.doc, to.enc);
        let at = Doc::new(doc.file.clone(), doc.version, file.text().clone());
        Ok(match self {
            Ask::Symbols => {
                Value::Array(file.outline().iter().map(|i| symbol(i, &at, enc)).collect())
            }
            Ask::Folds => Value::Array(
                file.folds()
                    .iter()
                    .map(|f| {
                        let kind = match f.kind {
                            FoldKind::Region => "region",
                            FoldKind::Comment => "comment",
                        };
                        obj([
                            ("startLine", f.start_line.into()),
                            ("endLine", f.end_line.into()),
                            ("kind", kind.into()),
                        ])
                    })
                    .collect(),
            ),
            Ask::Definition { at: offset } => match file.declaration_at(offset)? {
                Some(DeclRef {
                    at: Some((f, span)),
                    ..
                }) if f == doc.file => obj([
                    ("uri", to.uri.into()),
                    ("range", at.range(span.start, span.end, enc)),
                ]),
                _ => Value::Null,
            },
            Ask::Signature { at: offset } => match file.signature_at(offset)? {
                Some(help) => signature_help(&help, enc),
                None => Value::Null,
            },
            Ask::Hover { at: offset } => match file.hover(offset)? {
                Some(h) => obj([
                    (
                        "contents",
                        obj([("kind", "markdown".into()), ("value", markdown(&h).into())]),
                    ),
                    ("range", at.range(h.range.start, h.range.end, enc)),
                ]),
                None => Value::Null,
            },
            Ask::References {
                at: offset,
                declaration,
            } => {
                let uses = match file.declaration_at(offset)? {
                    Some(decl) => file.uses(&decl)?,
                    None => return Ok(Value::Null),
                };
                let kept = (uses.iter())
                    .filter(|u| u.file == doc.file && (declaration || u.kind != UseKind::Decl));
                Value::Array(
                    kept.map(|u| {
                        obj([
                            ("uri", to.uri.into()),
                            ("range", at.range(u.range.start, u.range.end, enc)),
                        ])
                    })
                    .collect(),
                )
            }
            Ask::Highlights { at: offset } => {
                let uses = match file.declaration_at(offset)? {
                    Some(decl) => file.uses(&decl)?,
                    None => return Ok(Value::Null),
                };
                let here = uses.iter().filter(|u| u.file == doc.file);
                Value::Array(
                    here.map(|u| {
                        let kind: i64 = match u.kind {
                            UseKind::Write => 3,
                            UseKind::Decl | UseKind::Read => 2,
                        };
                        obj([
                            ("range", at.range(u.range.start, u.range.end, enc)),
                            ("kind", kind.into()),
                        ])
                    })
                    .collect(),
                )
            }
            Ask::Complete { at: offset } => {
                let got = file.complete(offset)?;
                if got.items.is_empty() {
                    return Ok(Value::Null);
                }
                let items = got.items.iter().map(|c| completion(c, &at, enc)).collect();
                obj([
                    ("isIncomplete", got.truncated.into()),
                    ("items", Value::Array(items)),
                ])
            }
            Ask::Actions { wanted: false, .. } => Value::Array(Vec::new()),
            Ask::Actions {
                start,
                end,
                wanted: true,
            } => {
                let ds = file.diagnostics(Depth::Full)?;
                let touching = ds
                    .iter()
                    .filter(|d| d.span.start <= end && start <= d.span.end);
                Value::Array(touching.flat_map(|d| actions(d, &at, to)).collect())
            }
            Ask::Format => match file.format_edits(&Style::default())? {
                None => Value::Null,
                Some(edits) => Value::Array(
                    (edits.iter())
                        .map(|(span, text)| {
                            obj([
                                ("range", at.range(span.start, span.end, enc)),
                                ("newText", text.as_str().into()),
                            ])
                        })
                        .collect(),
                ),
            },
        })
    }
}

/// A code block with the title, then the type, then the doc (lsp.md 7).
/// `help` as LSP's `SignatureHelp`, each parameter by its offsets in the label in `enc`'s units.
fn signature_help(help: &SignatureHelp, enc: Encoding) -> Value {
    let units = |s: &str| match enc {
        Encoding::Utf8 => s.len(),
        Encoding::Utf16 => s.encode_utf16().count(),
    };
    let signatures = help.signatures.iter().map(|s| {
        let offset = |at: u32| units(s.label.get(..at as usize).unwrap_or("")) as i64;
        let params = s.params.iter().map(|p| {
            let label = Value::Array(vec![offset(p.start).into(), offset(p.end).into()]);
            obj([("label", label)])
        });
        let mut fields = vec![
            ("label", s.label.as_str().into()),
            ("parameters", Value::Array(params.collect())),
        ];
        if let Some(docs) = &s.docs {
            let docs = obj([("kind", "markdown".into()), ("value", docs.as_str().into())]);
            fields.push(("documentation", docs));
        }
        if let Some(p) = s.active_param {
            fields.push(("activeParameter", p.into()));
        }
        object(fields)
    });
    let mut fields = vec![
        ("signatures", Value::Array(signatures.collect())),
        ("activeSignature", help.active_signature.into()),
    ];
    // For clients that read only the help's own (LSP before 3.16): the active signature's.
    let active = help.signatures.get(help.active_signature as usize);
    if let Some(p) = active.and_then(|s| s.active_param) {
        fields.push(("activeParameter", p.into()));
    }
    object(fields)
}

fn object(fields: Vec<(&str, Value)>) -> Value {
    Value::Object(
        fields
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

fn markdown(h: &Hover) -> String {
    let mut out = format!("```cpl\n{}\n```", h.title);
    if let Some(ty) = &h.ty {
        out.push_str(&format!("\n\n`{ty}`"));
    }
    if let Some(docs) = &h.docs {
        out.push_str(&format!("\n\n{docs}"));
    }
    out
}

/// One item, plain text, ranked by `sortText` (lsp.md 6).
fn completion(c: &Completion, at: &Doc, enc: Encoding) -> Value {
    let kind: i64 = match c.kind {
        CompletionKind::Method => 2,
        CompletionKind::Field => 5,
        CompletionKind::Local | CompletionKind::Param => 6,
        CompletionKind::Function => 3,
        CompletionKind::Constant => 21,
        CompletionKind::Struct | CompletionKind::Domain => 22,
        CompletionKind::TypeParam => 25,
        CompletionKind::Trait => 8,
        CompletionKind::Type => 7,
        CompletionKind::Enum => 13,
        CompletionKind::Variant => 20,
    };
    let (span, text) = &c.insert;
    let mut item = obj([
        ("label", c.label.as_str().into()),
        ("kind", kind.into()),
        ("detail", c.detail.as_str().into()),
        ("sortText", format!("{:06}", c.sort).into()),
        ("filterText", c.label.as_str().into()),
        ("insertTextFormat", Value::Int(1)),
        (
            "textEdit",
            obj([
                ("range", at.range(span.start, span.end, enc)),
                ("newText", text.as_str().into()),
            ]),
        ),
    ]);
    if let (Some(docs), Some(fields)) = (&c.docs, item.as_object_mut()) {
        let docs = obj([("kind", "markdown".into()), ("value", docs.as_str().into())]);
        fields.insert("documentation".into(), docs);
    }
    item
}

fn symbol(item: &OutlineItem, at: &Doc, enc: Encoding) -> Value {
    let kind: i64 = match item.kind {
        SymbolKind::Impl => 5,
        SymbolKind::Method => 6,
        SymbolKind::Field => 8,
        SymbolKind::Enum => 10,
        SymbolKind::Trait => 11,
        SymbolKind::Function => 12,
        SymbolKind::Constant => 14,
        SymbolKind::Variant => 22,
        SymbolKind::Struct => 23,
        SymbolKind::TypeAlias => 26,
    };
    let children = item.children.iter().map(|c| symbol(c, at, enc)).collect();
    obj([
        ("name", item.name.as_str().into()),
        ("kind", kind.into()),
        ("range", at.range(item.range.start, item.range.end, enc)),
        (
            "selectionRange",
            at.range(item.name_range.start, item.name_range.end, enc),
        ),
        ("children", Value::Array(children)),
    ])
}

/// One `quickfix` per fix of `d`, preferred when it is the only one.
fn actions(d: &Diagnostic, at: &Doc, to: &At) -> Vec<Value> {
    let diagnostic = crate::publish::one(d, at, to.enc);
    (d.fixes.iter())
        .map(|fix| {
            let edits: Vec<Value> = (fix.edits.iter())
                .map(|(span, text)| {
                    obj([
                        ("range", at.range(span.start, span.end, to.enc)),
                        ("newText", text.as_str().into()),
                    ])
                })
                .collect();
            let edit = match to.versioned {
                true => {
                    let document = obj([("uri", to.uri.into()), ("version", at.version.into())]);
                    let change = obj([("textDocument", document), ("edits", Value::Array(edits))]);
                    obj([("documentChanges", Value::Array(vec![change]))])
                }
                false => obj([("changes", obj([(to.uri, Value::Array(edits))]))]),
            };
            obj([
                ("title", fix.title.as_str().into()),
                ("kind", "quickfix".into()),
                ("diagnostics", Value::Array(vec![diagnostic.clone()])),
                ("isPreferred", (d.fixes.len() == 1).into()),
                ("edit", edit),
            ])
        })
        .collect()
}
