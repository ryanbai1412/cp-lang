//! Answers on one document at the revision a request was queued at: `documentSymbol`,
//! `foldingRange` and `formatting` from its syntax, `codeAction` from its diagnostics' fixes,
//! `definition`, `hover`, `references`, `documentHighlight`, `completion`, `signatureHelp`,
//! `prepareRename`, `rename` and `semanticTokens/full` from its name index (lsp.md 6, 7, structure.md, resolution.md §5).
use crate::doc::{Doc, Encoding};
use cpl_api::{
    Answer, Completion, CompletionKind, DeclKey, DeclRef, Depth, Diagnostic, Edit, FileApi,
    FoldKind, Highlight, Hover, OutlineItem, RenameError, SignatureHelp, SymbolKind, TokenKind,
    UseKind,
};
use cpl_json::{obj, Value};
use std::collections::BTreeMap;

/// `lsp.md` §8's legend, append-only: a token's type and modifier bits index these.
pub(crate) const TOKEN_TYPES: [&str; 16] = [
    "keyword",
    "type",
    "function",
    "method",
    "property",
    "variable",
    "parameter",
    "enumMember",
    "number",
    "string",
    "comment",
    "operator",
    "decorator",
    "domain",
    "typeParameter",
    "namespace",
];
pub(crate) const TOKEN_MODIFIERS: [&str; 4] =
    ["declaration", "readonly", "mutable", "defaultLibrary"];

const METHODS: [&str; 14] = [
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
    "textDocument/prepareRename",
    "textDocument/rename",
    "textDocument/semanticTokens/full",
    "textDocument/inlayHint",
];

/// A request on one document, queued behind the edits before it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Ask {
    Symbols,
    Folds,
    /// `line_width` is the client's `cpl.lineWidth` option, for a file in no project.
    Format {
        line_width: Option<usize>,
    },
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
    /// The name at byte `at` and how it reads, if a rename takes it.
    PrepareRename {
        at: u32,
    },
    /// What the name at byte `at` names, renamed `to` everywhere it is named.
    Rename {
        at: u32,
        to: String,
    },
    /// What each name in the document is.
    Tokens,
    InlayHints(cpl_api::Span),
}

/// Where an answer goes: the document, its encoding and the client's edit support.
pub(crate) struct At<'a> {
    pub(crate) uri: &'a str,
    pub(crate) doc: &'a Doc,
    pub(crate) enc: Encoding,
    pub(crate) versioned: bool,
    /// Every open document by URI, which a rename may edit.
    pub(crate) docs: &'a BTreeMap<String, Doc>,
    /// The URI std's module files are under, if they are files the client can open.
    pub(crate) std_root: Option<&'a str>,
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
            2 => Ask::Format {
                line_width: (params.at(&["options", "cpl.lineWidth"]).as_i64())
                    .and_then(|n| usize::try_from(n).ok())
                    .filter(|n| (40..=200).contains(n)),
            },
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
            9 => Ask::Signature {
                at: doc.offset(params.at(&["position"]), enc)?,
            },
            10 => Ask::PrepareRename {
                at: doc.offset(params.at(&["position"]), enc)?,
            },
            11 => Ask::Rename {
                at: doc.offset(params.at(&["position"]), enc)?,
                to: params.at(&["newName"]).as_str()?.to_string(),
            },
            12 => Ask::Tokens,
            _ => Ask::InlayHints(cpl_api::Span::new(
                doc.offset(params.at(&["range", "start"]), enc)?,
                doc.offset(params.at(&["range", "end"]), enc)?,
            )),
        })
    }

    /// Whether an edit takes this answer's worth away (`Job::superseded_by_edit`): edits to
    /// apply to the text it was asked on, or tokens for the whole of it.
    pub(crate) fn superseded_by_edit(&self) -> bool {
        match self {
            Ask::Format { .. }
            | Ask::Actions { .. }
            | Ask::Rename { .. }
            | Ask::Tokens
            | Ask::InlayHints(_) => true,
            Ask::Symbols
            | Ask::Folds
            | Ask::Definition { .. }
            | Ask::Hover { .. }
            | Ask::References { .. }
            | Ask::Highlights { .. }
            | Ask::Complete { .. }
            | Ask::Signature { .. }
            | Ask::PrepareRename { .. } => false,
        }
    }

    pub(crate) fn method(&self) -> &'static str {
        match self {
            Ask::Symbols => METHODS[0],
            Ask::Folds => METHODS[1],
            Ask::Format { .. } => METHODS[2],
            Ask::Actions { .. } => METHODS[3],
            Ask::Definition { .. } => METHODS[4],
            Ask::Hover { .. } => METHODS[5],
            Ask::References { .. } => METHODS[6],
            Ask::Highlights { .. } => METHODS[7],
            Ask::Complete { .. } => METHODS[8],
            Ask::Signature { .. } => METHODS[9],
            Ask::PrepareRename { .. } => METHODS[10],
            Ask::Rename { .. } => METHODS[11],
            Ask::Tokens => METHODS[12],
            Ask::InlayHints(_) => METHODS[13],
        }
    }

    /// The answer on `file` at the revision the request was queued at; positions come from
    /// that revision's text, which a later edit may have moved past.
    /// A request a rename refuses, or whose answer an edit since moved, fails with its code.
    pub(crate) fn answer(self, file: &FileApi, to: &At) -> Answer<Result<Value, Failed>> {
        let (doc, enc) = (to.doc, to.enc);
        let at = Doc::new(doc.file.clone(), doc.version, file.text().clone());
        Ok(Ok(match self {
            Ask::Symbols => Value::Array(
                file.outline()?
                    .iter()
                    .map(|i| symbol(i, &at, enc))
                    .collect(),
            ),
            Ask::Tokens => obj([("data", tokens(&file.highlights()?, &at, enc))]),
            Ask::InlayHints(range) => Value::Array(
                file.inlay_hints(range)?
                    .into_iter()
                    .map(|(offset, label)| {
                        obj([
                            ("position", at.position(offset, enc)),
                            ("label", label.into()),
                            ("kind", Value::Int(1)),
                        ])
                    })
                    .collect(),
            ),
            Ask::Folds => Value::Array(
                file.folds()?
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
                Some(decl) => location(file, &decl, to, &at)?,
                None => Value::Null,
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
                    ("card", card(&h)),
                ]),
                None => Value::Null,
            },
            Ask::References {
                at: offset,
                declaration,
            } => {
                let uses = match file.declaration_at(offset)? {
                    Some(decl) => file.uses(&decl)?,
                    None => return Ok(Ok(Value::Null)),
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
                    None => return Ok(Ok(Value::Null)),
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
                    return Ok(Ok(Value::Null));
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
                let touching = (ds.iter().enumerate())
                    .filter(|(_, d)| d.span.start <= end && start <= d.span.end);
                Value::Array(touching.flat_map(|(i, d)| actions(d, i, &at, to)).collect())
            }
            Ask::Format { line_width } => match file.format_edits_or(cpl_api::Style {
                line_width: line_width.unwrap_or(cpl_api::Style::default().line_width),
                ..cpl_api::Style::default()
            })? {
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
            Ask::PrepareRename { at: offset } => match file.name_at(offset)? {
                None => Value::Null,
                Some((range, decl)) => {
                    let name = &file.text()[range.start as usize..range.end as usize];
                    // Renamed to itself, a name is refused only for what refuses any rename.
                    match file.rename(&decl, name)? {
                        Ok(_) | Err(RenameError::Unchanged) => obj([
                            ("range", at.range(range.start, range.end, enc)),
                            ("placeholder", name.into()),
                        ]),
                        Err(e) => return Ok(Err(refused(&e))),
                    }
                }
            },
            Ask::Rename {
                at: offset,
                to: name,
            } => {
                let Some(decl) = file.declaration_at(offset)? else {
                    return Ok(Ok(Value::Null));
                };
                match file.rename(&decl, &name)? {
                    Ok(edits) => return Ok(workspace_edit(&edits, file, to)),
                    Err(RenameError::Unchanged) => return Ok(workspace_edit(&[], file, to)),
                    Err(e) => return Ok(Err(refused(&e))),
                }
            }
        }))
    }
}

/// A failed request's error code and message.
pub(crate) type Failed = (i64, &'static str);

/// Why a rename is refused, as LSP's error (lsp.md 7).
fn refused(e: &RenameError) -> Failed {
    let failed = |message| (crate::REQUEST_FAILED, message);
    match e {
        RenameError::NotInWorkspace => {
            failed("only a name declared in an open file can be renamed")
        }
        RenameError::InvalidName => failed("the new name is a keyword or not one name"),
        RenameError::Conflict { .. } => failed("the new name would change what a name means"),
        RenameError::Unchanged => failed("the new name is the name already"),
        RenameError::Stale => crate::STALE,
        RenameError::Internal(_) => (
            crate::INTERNAL_ERROR,
            "the compiler failed on the renamed program",
        ),
    }
}

/// `edits` as LSP's `WorkspaceEdit`, each file's at its open document's version; a document
/// edited past the snapshot fails it, its offsets no longer the document's.
fn workspace_edit(edits: &[Edit], file: &FileApi, to: &At) -> Result<Value, Failed> {
    let mut by_file: BTreeMap<&cpl_api::FileId, Vec<&Edit>> = BTreeMap::new();
    for e in edits {
        by_file.entry(&e.file).or_default().push(e);
    }
    let mut changes = Vec::new();
    for (f, edits) in by_file {
        let held = file.snapshot().file(f).map(|h| h.text().clone());
        let open = to.docs.iter().find(|(_, d)| d.file == *f);
        let Some((uri, doc)) = open.filter(|(_, d)| held.as_ref() == Some(&d.text)) else {
            return Err(crate::STALE);
        };
        let edits = (edits.iter())
            .map(|e| {
                obj([
                    ("range", doc.range(e.range.start, e.range.end, to.enc)),
                    ("newText", e.text.as_str().into()),
                ])
            })
            .collect();
        changes.push((uri, doc.version, Value::Array(edits)));
    }
    Ok(match to.versioned {
        true => {
            let one = |(uri, version, edits): (&String, i32, Value)| {
                let document = obj([("uri", uri.as_str().into()), ("version", version.into())]);
                obj([("textDocument", document), ("edits", edits)])
            };
            obj([(
                "documentChanges",
                Value::Array(changes.into_iter().map(one).collect()),
            )])
        }
        false => {
            let by_uri = changes
                .into_iter()
                .map(|(uri, _, edits)| (uri.clone(), edits));
            obj([("changes", Value::Object(by_uri.collect()))])
        }
    })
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

/// Beyond LSP, for a client that lays out a card: the head (`title`, `type`) and the doc in
/// parts, a part the doc lacks left out.
fn card(h: &Hover) -> Value {
    let mut o = match cpl_api::Wire::to_json(&h.card) {
        Value::Object(o) => o,
        _ => Default::default(),
    };
    o.insert("title".into(), h.title.as_str().into());
    if let Some(ty) = &h.ty {
        o.insert("type".into(), ty.as_str().into());
    }
    Value::Object(o)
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
        CompletionKind::Keyword => 14,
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
    if let (Some(empty), Some(fields)) = (c.call_empty, item.as_object_mut()) {
        fields.insert("callEmpty".into(), Value::Bool(empty));
    }
    if let (Some(gives), Some(fields)) = (&c.gives, item.as_object_mut()) {
        fields.insert("gives".into(), gives.as_str().into());
    }
    // Beyond LSP, as a hover's is: the head and the doc in parts, for a row and its card.
    // The foreign name the typed text matched: a client keeps the item while it is typed.
    if let (Some(alias), Some(fields)) = (&c.alias, item.as_object_mut()) {
        fields.insert("filterText".into(), alias.name.as_str().into());
        fields.insert("alias".into(), cpl_api::Wire::to_json(alias));
    }
    if let (Some(head), Some(fields)) = (&c.head, item.as_object_mut()) {
        let mut card = match cpl_api::Wire::to_json(&c.card) {
            Value::Object(o) => o,
            _ => Default::default(),
        };
        card.insert("title".into(), head.as_str().into());
        fields.insert("card".into(), Value::Object(card));
    }
    if let (false, Some(fields)) = (c.edits.is_empty(), item.as_object_mut()) {
        let edits = (c.edits.iter()).map(|(span, text)| {
            obj([
                ("range", at.range(span.start, span.end, enc)),
                ("newText", text.as_str().into()),
            ])
        });
        fields.insert("additionalTextEdits".into(), Value::Array(edits.collect()));
    }
    item
}

fn symbol(item: &OutlineItem, at: &Doc, enc: Encoding) -> Value {
    let kind: i64 = match item.kind {
        SymbolKind::Module => 2,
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

/// One `quickfix` per fix of `d`, the `index`th of the document's diagnostics, preferred when
/// it is the only one.
fn actions(d: &Diagnostic, index: usize, at: &Doc, to: &At) -> Vec<Value> {
    let diagnostic = crate::publish::one(d, index, to.uri, at, to.enc);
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
            let mut fields = vec![
                ("title", fix.title.as_str().into()),
                ("kind", "quickfix".into()),
                ("diagnostics", Value::Array(vec![diagnostic.clone()])),
                ("isPreferred", (d.fixes.len() == 1).into()),
                ("edit", edit),
            ];
            if let Some(p) = &fix.preview {
                let mut preview = vec![("code", p.code.as_str().into())];
                if let Some(when) = &p.when {
                    preview.push(("when", when.as_str().into()));
                }
                fields.push(("data", obj([("preview", object(preview))])));
            }
            object(fields)
        })
        .collect()
}

/// `highlights` as LSP's relative token data: per token its line and start, each from the one
/// before, its length, its type and its modifier bits, all in `enc`'s units.
/// Where `decl` writes its name, as a `Location`: in this document, or in another file the
/// client can open (std's module text only under `to.std_root`); `null` anywhere else (lsp.md 3).
fn location(file: &FileApi, decl: &DeclRef, to: &At, at: &Doc) -> Answer<Value> {
    if let DeclKey::Root(root) = &decl.key {
        let Some(uri) = crate::uri::root_uri(root, decl.std, to.std_root) else {
            return Ok(Value::Null);
        };
        let range = at.range(0, 0, to.enc);
        return Ok(obj([("uri", uri.into()), ("range", range)]));
    }
    let Some((f, span)) = &decl.at else {
        return Ok(Value::Null);
    };
    if *f == to.doc.file {
        let range = at.range(span.start, span.end, to.enc);
        return Ok(obj([("uri", to.uri.into()), ("range", range)]));
    }
    let Some(uri) = crate::uri::uri_of(f, decl.std, to.std_root, to.docs) else {
        return Ok(Value::Null);
    };
    let Some(text) = file.snapshot().source(f)? else {
        return Ok(Value::Null);
    };
    let range = Doc::new(f.clone(), 0, text).range(span.start, span.end, to.enc);
    Ok(obj([("uri", uri.into()), ("range", range)]))
}

fn tokens(highlights: &[Highlight], at: &Doc, enc: Encoding) -> Value {
    let mut data = Vec::with_capacity(highlights.len() * 5);
    let (mut line, mut start) = (0, 0);
    for h in highlights {
        let m = h.mods;
        let (l, s) = at.line_col(h.range.start, enc);
        let (_, e) = at.line_col(h.range.end, enc);
        let kind = match h.kind {
            TokenKind::Keyword => 0,
            TokenKind::Type => 1,
            TokenKind::Function => 2,
            TokenKind::Method => 3,
            TokenKind::Property => 4,
            TokenKind::Variable => 5,
            TokenKind::Parameter => 6,
            TokenKind::EnumMember => 7,
            TokenKind::Domain => 13,
            TokenKind::TypeParameter => 14,
            TokenKind::Namespace => 15,
            TokenKind::Decorator => 12,
        };
        let mods = [m.declaration, m.readonly, m.mutable, m.default_library];
        let mods = (mods.iter().enumerate()).fold(0, |bits, (i, on)| bits | u32::from(*on) << i);
        let from = if l == line { start } else { 0 };
        data.extend([l - line, s - from, e.saturating_sub(s), kind, mods]);
        (line, start) = (l, s);
    }
    Value::Array(data.into_iter().map(Value::from).collect())
}
