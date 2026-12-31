//! `textDocument/publishDiagnostics` from the api's diagnostics (lsp.md 6).
use crate::doc::{Doc, Encoding};
use cpl_api::{Diagnostic, Severity};
use cpl_json::{obj, Value};

/// `ds` on `doc`, the document at `uri`, each as `one` maps it and its `data` its index.
pub(crate) fn diagnostics(ds: &[Diagnostic], uri: &str, doc: &Doc, enc: Encoding) -> Value {
    Value::Array(
        (ds.iter().enumerate())
            .map(|(i, d)| one(d, i, uri, doc, enc))
            .collect(),
    )
}

/// One diagnostic of `doc` (at `uri`) as LSP's `Diagnostic` (lsp.md 6): its severity, code
/// and the code's page, the message with notes and help as `cpl check` writes them, each label
/// a `relatedInformation` in the same document, `Unnecessary` for code that does nothing, and
/// `index` (its place in the published list) as `data`.
pub(crate) fn one(d: &Diagnostic, index: usize, uri: &str, doc: &Doc, enc: Encoding) -> Value {
    let severity = match d.severity {
        Severity::Error => 1,
        Severity::Warning => 2,
        Severity::Note => 3,
    };
    let mut fields = vec![
        ("range", doc.range(d.span.start, d.span.end, enc)),
        ("severity", Value::Int(severity)),
        ("code", d.code.0.into()),
        ("source", "cpl".into()),
        ("message", d.lsp_message().into()),
        ("data", Value::Int(index as i64)),
    ];
    if let Some(href) = cpl_api::code_page(d.code.0) {
        fields.push(("codeDescription", obj([("href", href.into())])));
    }
    if !d.notes.is_empty() || d.help_line().is_some() {
        let notes = d.notes.iter().map(|note| note.as_str().into()).collect();
        let help = d.help_line();
        let repeats_fix = help.is_some_and(|h| d.fixes.iter().any(|f| f.title == h));
        fields.push((
            "details",
            obj([
                ("headline", d.message.as_str().into()),
                ("notes", Value::Array(notes)),
                ("help", help.map_or(Value::Null, Value::from)),
                ("helpIsFix", repeats_fix.into()),
            ]),
        ));
    }
    if !d.labels.is_empty() {
        let related = (d.labels.iter()).map(|l| {
            let range = doc.range(l.span.start, l.span.end, enc);
            let location = obj([("uri", uri.into()), ("range", range)]);
            obj([
                ("location", location),
                ("message", l.message.as_str().into()),
            ])
        });
        fields.push(("relatedInformation", Value::Array(related.collect())));
    }
    if cpl_api::unnecessary(d.code) {
        fields.push(("tags", Value::Array(vec![Value::Int(UNNECESSARY)])));
    }
    Value::Object(
        fields
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

/// LSP's `DiagnosticTag.Unnecessary`.
const UNNECESSARY: i64 = 1;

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

#[cfg(test)]
mod tests {
    use super::*;
    use cpl_api::{Code, FileId, Span};

    /// Every part of a diagnostic reaches the editor: code page, message with note and help,
    /// each label as related information in the same document, the tag, and the index.
    #[test]
    fn a_diagnostic_publishes_every_part_it_has() {
        let doc = Doc::new(FileId::new("/a.cp"), 1, "let x = 1\nx + 2\n".into());
        let d = Diagnostic::warning(Code("W0101"), Span::new(10, 15), "dropped")
            .with_label(Span::new(4, 5), "`x` is here")
            .with_note("n")
            .with_help("h");
        let v = one(&d, 3, "file:///a.cp", &doc, Encoding::Utf16);
        assert_eq!(
            v.at(&["message"]).as_str(),
            Some("dropped\nnote: n\nhelp: h")
        );
        let page = Some("https://cp-lang.org/errors/W0101");
        assert_eq!(v.at(&["codeDescription", "href"]).as_str(), page);
        assert_eq!(v.at(&["data"]).as_i64(), Some(3));
        assert_eq!(v.at(&["details", "headline"]).as_str(), Some("dropped"));
        assert_eq!(v.at(&["details", "help"]).as_str(), Some("h"));
        assert_eq!(
            v.at(&["details", "notes"]).as_array().unwrap()[0].as_str(),
            Some("n")
        );
        assert_eq!(v.at(&["tags"]).as_array().map(<[Value]>::len), Some(1));
        assert_eq!(
            v.at(&["tags"]).as_array().unwrap()[0].as_i64(),
            Some(UNNECESSARY)
        );
        let related = v.at(&["relatedInformation"]).as_array().unwrap();
        assert_eq!(related.len(), 1);
        let r = &related[0];
        assert_eq!(r.at(&["location", "uri"]).as_str(), Some("file:///a.cp"));
        assert_eq!(
            r.at(&["location", "range", "start", "character"]).as_u32(),
            Some(4)
        );
        assert_eq!(r.at(&["message"]).as_str(), Some("`x` is here"));
    }

    #[test]
    fn a_diagnostic_without_labels_tags_or_page_omits_them() {
        let doc = Doc::new(FileId::new("/a.cp"), 1, "x\n".into());
        let d = Diagnostic::error(Code("E0201"), Span::new(0, 1), "no `x`");
        let v = one(&d, 0, "file:///a.cp", &doc, Encoding::Utf16);
        assert!(v.at(&["relatedInformation"]).is_null() && v.at(&["tags"]).is_null());
        assert_eq!(v.at(&["message"]).as_str(), Some("no `x`"));
        assert_eq!(v.at(&["data"]).as_i64(), Some(0));
    }
}
