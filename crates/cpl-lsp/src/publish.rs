//! `textDocument/publishDiagnostics` from the api's diagnostics (lsp.md 6).
use crate::doc::{Doc, Encoding};
use cpl_api::Diagnostic;
use cpl_json::{obj, Value};

pub(crate) fn diagnostics(ds: &[Diagnostic], doc: &Doc, enc: Encoding) -> Value {
    Value::Array(ds.iter().map(|d| one(d, doc, enc)).collect())
}

pub(crate) fn one(d: &Diagnostic, doc: &Doc, enc: Encoding) -> Value {
    let severity = match d.severity {
        cpl_diag_severity::Error => 1,
        cpl_diag_severity::Warning => 2,
        cpl_diag_severity::Note => 3,
    };
    let mut message = d.message.clone();
    for n in &d.notes {
        message += &format!("\nnote: {n}");
    }
    if let Some(h) = &d.help {
        message += &format!("\nhelp: {h}");
    }
    obj([
        ("range", doc.range(d.span.start, d.span.end, enc)),
        ("severity", Value::Int(severity)),
        ("code", d.code.0.into()),
        ("source", "cpl".into()),
        ("message", message.into()),
    ])
}

use cpl_api::Severity as cpl_diag_severity;

pub(crate) fn message(uri: &str, version: Option<i32>, list: Value) -> Value {
    let mut params = vec![("uri", uri.into()), ("diagnostics", list)];
    if let Some(v) = version {
        params.push(("version", Value::Int(v.into())));
    }
    let params = params
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
    obj([
        ("jsonrpc", "2.0".into()),
        ("method", "textDocument/publishDiagnostics".into()),
        ("params", Value::Object(params)),
    ])
}

/// The list for a document version the compiler panicked on (`cpl/skip`, web.md 4): one
/// internal error on its first line in place of the compiler's diagnostics.
pub(crate) fn stopped(doc: &Doc, enc: Encoding) -> Value {
    let end = doc.text.find(['\n', '\r']).unwrap_or(doc.text.len());
    let message = "the compiler stopped on this version of the document; this is a bug in \
                   cpl, not in the program: edit the code to try again, and report it";
    Value::Array(vec![obj([
        ("range", doc.range(0, end as u32, enc)),
        ("severity", Value::Int(1)),
        ("code", cpl_api::codes::INTERNAL.0.into()),
        ("source", "cpl".into()),
        ("message", message.into()),
    ])])
}

/// An empty list for a closed or dropped document.
pub(crate) fn clear(uri: &str) -> Value {
    message(uri, None, Value::Array(Vec::new()))
}
