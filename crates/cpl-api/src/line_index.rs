//! Lines and columns of a text (core.md §7): `\n`, `\r\n` and `\r` each end a line, as LSP
//! says, and columns count UTF-8 bytes or UTF-16 code units.

/// Where each line of one text starts, and the text it indexes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineIndex {
    text: std::sync::Arc<str>,
    /// The byte each line starts at; the first is 0.
    starts: Vec<u32>,
}

impl LineIndex {
    pub fn new(text: std::sync::Arc<str>) -> LineIndex {
        let b = text.as_bytes();
        let mut starts = vec![0];
        let mut i = 0;
        while i < b.len() {
            match b[i] {
                b'\r' if b.get(i + 1) == Some(&b'\n') => {
                    i += 2;
                    starts.push(i as u32);
                }
                b'\r' | b'\n' => {
                    i += 1;
                    starts.push(i as u32);
                }
                _ => i += 1,
            }
        }
        LineIndex { text, starts }
    }

    /// `offset` moved down to a char boundary, and to the end of its line when it falls
    /// between a `\r` and its `\n`.
    fn settle(&self, offset: u32) -> u32 {
        let mut at = (offset as usize).min(self.text.len());
        while !self.text.is_char_boundary(at) {
            at -= 1;
        }
        let b = self.text.as_bytes();
        if at > 0 && b[at - 1] == b'\r' && b.get(at) == Some(&b'\n') {
            at -= 1;
        }
        at as u32
    }

    /// The line `offset` is on and the start of that line.
    fn line_of(&self, offset: u32) -> (usize, u32) {
        let line = self.starts.partition_point(|s| *s <= offset) - 1;
        (line, self.starts[line])
    }

    /// The end of line `line`'s content, before its line break.
    fn line_end(&self, line: usize) -> u32 {
        let end = self
            .starts
            .get(line + 1)
            .copied()
            .unwrap_or(self.text.len() as u32);
        let content = &self.text.as_bytes()[self.starts[line] as usize..end as usize];
        let brk = match content {
            [.., b'\r', b'\n'] => 2,
            [.., b'\n'] | [.., b'\r'] => 1,
            _ => 0,
        };
        end - brk
    }

    /// The 0-based line and UTF-8 byte column of `offset`.
    pub fn line_col(&self, offset: u32) -> (u32, u32) {
        let at = self.settle(offset);
        let (line, start) = self.line_of(at);
        (line as u32, at - start)
    }

    /// The 0-based line and UTF-16 column of `offset`.
    pub fn to_utf16(&self, offset: u32) -> (u32, u32) {
        let at = self.settle(offset);
        let (line, start) = self.line_of(at);
        let col = self.text[start as usize..at as usize]
            .encode_utf16()
            .count();
        (line as u32, col as u32)
    }

    /// The offset of a UTF-16 position: a column past the line's end is its end, and a column
    /// inside a surrogate pair is the char's start; `None` for a line past the end.
    pub fn from_utf16(&self, line: u32, col: u32) -> Option<u32> {
        let (start, end) = self.bounds(line)?;
        let mut units = 0;
        for (i, c) in self.text[start as usize..end as usize].char_indices() {
            units += c.len_utf16() as u32;
            if units > col {
                return Some(start + i as u32);
            }
        }
        Some(end)
    }

    /// The offset of a UTF-8 position, clamped and rounded down like `from_utf16`.
    pub fn from_utf8(&self, line: u32, col: u32) -> Option<u32> {
        let (start, end) = self.bounds(line)?;
        Some(self.settle(start.saturating_add(col).min(end)))
    }

    fn bounds(&self, line: u32) -> Option<(u32, u32)> {
        let start = *self.starts.get(line as usize)?;
        Some((start, self.line_end(line as usize)))
    }
}

#[cfg(test)]
mod tests;
