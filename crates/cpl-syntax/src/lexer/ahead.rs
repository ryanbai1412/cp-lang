//! Where the next `]` and line break lie, for what a token asks of the rest of its line.

use super::Lexer;

/// `(from, at)`: no such byte lies in `from..at`, and `at` holds one or is the source's end.
type Mark = (usize, usize);

/// The next `]` and line break at or after a place. A number asks whether its line goes on to
/// close a bracket; a mark answers every place up to its byte, and the lexer only moves
/// forward, so a line of many numbers is read once, not once per number.
pub(super) struct Ahead {
    rbracket: Mark,
    newline: Mark,
}

impl Default for Ahead {
    fn default() -> Self {
        Ahead {
            rbracket: (usize::MAX, 0),
            newline: (usize::MAX, 0),
        }
    }
}

impl Lexer<'_> {
    /// Whether the rest of the line from here has a `]`.
    pub(super) fn line_closes_bracket(&mut self) -> bool {
        let close = next(&mut self.ahead.rbracket, self.bytes, self.pos, b']');
        close < next(&mut self.ahead.newline, self.bytes, self.pos, b'\n')
    }
}

/// Where the next `byte` is at or after `pos`, from `mark` when it covers `pos`.
fn next(mark: &mut Mark, bytes: &[u8], pos: usize, byte: u8) -> usize {
    if pos < mark.0 || pos > mark.1 {
        let at = bytes[pos..].iter().position(|&b| b == byte);
        *mark = (pos, at.map_or(bytes.len(), |i| pos + i));
    }
    mark.1
}
