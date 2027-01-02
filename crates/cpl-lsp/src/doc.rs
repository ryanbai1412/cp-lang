//! An open document: its text, version and the positions of its lines (lsp.md 3, 4).
use cpl_api::{FileId, LineIndex};
use cpl_json::{obj, Value};
use std::sync::Arc;

/// The position encoding `initialize` agreed on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Encoding {
    Utf8,
    Utf16,
}

impl Encoding {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Encoding::Utf8 => "utf-8",
            Encoding::Utf16 => "utf-16",
        }
    }
}

#[derive(Clone)]
pub(crate) struct Doc {
    pub(crate) file: FileId,
    pub(crate) version: i32,
    pub(crate) text: Arc<str>,
    pub(crate) index: LineIndex,
    pub(crate) roles: Arc<std::sync::OnceLock<cpl_api::StressRoles>>,
}

/// A change whose range lies outside the document.
pub(crate) struct BadRange;

impl Doc {
    pub(crate) fn new(file: FileId, version: i32, text: Arc<str>) -> Doc {
        let index = LineIndex::new(text.clone());
        Doc {
            file,
            version,
            text,
            index,
            roles: Default::default(),
        }
    }

    /// The byte offset of an LSP position, `None` past the last line.
    pub(crate) fn offset(&self, pos: &Value, enc: Encoding) -> Option<u32> {
        let line = pos.get("line")?.as_u32()?;
        let col = pos.get("character")?.as_u32()?;
        match enc {
            Encoding::Utf8 => self.index.from_utf8(line, col),
            Encoding::Utf16 => self.index.from_utf16(line, col),
        }
    }

    /// The line and column of byte `offset`, the column in `enc`'s units.
    pub(crate) fn line_col(&self, offset: u32, enc: Encoding) -> (u32, u32) {
        match enc {
            Encoding::Utf8 => self.index.line_col(offset),
            Encoding::Utf16 => self.index.to_utf16(offset),
        }
    }

    pub(crate) fn position(&self, offset: u32, enc: Encoding) -> Value {
        let (line, col) = self.line_col(offset, enc);
        obj([("line", line.into()), ("character", col.into())])
    }

    pub(crate) fn range(&self, start: u32, end: u32, enc: Encoding) -> Value {
        obj([
            ("start", self.position(start, enc)),
            ("end", self.position(end, enc)),
        ])
    }

    /// Applies one `contentChanges` entry: a range replaces that range, none the whole text.
    pub(crate) fn change(&mut self, c: &Value, enc: Encoding) -> Result<(), BadRange> {
        let new = c.get("text").and_then(Value::as_str).ok_or(BadRange)?;
        let text = match c.get("range") {
            None => new.to_string(),
            Some(r) => {
                let start = r.get("start").and_then(|p| self.offset(p, enc));
                let end = r.get("end").and_then(|p| self.offset(p, enc));
                let (Some(start), Some(end)) = (start, end) else {
                    return Err(BadRange);
                };
                if start > end {
                    return Err(BadRange);
                }
                let (start, end) = (start as usize, end as usize);
                [&self.text[..start], new, &self.text[end..]].concat()
            }
        };
        self.roles = Default::default();
        self.text = text.into();
        self.index = LineIndex::new(self.text.clone());
        Ok(())
    }
}
