//! `LineIndex` round trips on texts with every line break, astral and
//! combining chars, and empty lines.
use super::LineIndex;

fn index(s: &str) -> LineIndex {
    LineIndex::new(s.into())
}

const TEXTS: [&str; 6] = [
    "",
    "let x = 1\nprint(x)\n",
    "a\r\nb\rc\n\nd",
    "let s = \"𝄞é\"\r\n// x\u{301}y\n",
    "\n\n\r\r\n",
    "fn f():\n\tlet 𝔸 = 2\n    print(𝔸)",
];

#[test]
fn every_char_start_round_trips_in_both_encodings() {
    for t in TEXTS {
        let ix = index(t);
        for (at, _) in t.char_indices().chain([(t.len(), ' ')]) {
            let at = at as u32;
            let want = ix.settle(at);
            let (l, c) = ix.to_utf16(at);
            assert_eq!(ix.from_utf16(l, c), Some(want), "{t:?} utf16 at {at}");
            let (l, c) = ix.line_col(at);
            assert_eq!(ix.from_utf8(l, c), Some(want), "{t:?} utf8 at {at}");
        }
    }
}

#[test]
fn a_lone_cr_ends_a_line_as_lsp_says() {
    let ix = index("let x = 1\rprint(x)");
    assert_eq!(ix.line_col(10), (1, 0));
    assert_eq!(ix.line_col(9), (0, 9));
}

#[test]
fn between_cr_and_lf_is_the_end_of_the_line() {
    let ix = index("ab\r\ncd");
    assert_eq!(ix.line_col(3), (0, 2));
    assert_eq!(ix.line_col(4), (1, 0));
}

#[test]
fn columns_past_the_end_clamp_and_lines_past_the_end_are_none() {
    let ix = index("ab\ncd");
    assert_eq!(ix.from_utf16(0, 99), Some(2));
    assert_eq!(ix.from_utf8(1, 99), Some(5));
    assert_eq!(ix.from_utf16(2, 0), None);
    assert_eq!(ix.from_utf8(1, u32::MAX), Some(5));
    assert_eq!(ix.from_utf16(1, u32::MAX), Some(5));
    assert_eq!(ix.from_utf8(u32::MAX, u32::MAX), None);
}

#[test]
fn a_column_inside_a_surrogate_pair_is_the_chars_start() {
    let ix = index("𝄞x");
    assert_eq!(ix.from_utf16(0, 1), Some(0));
    assert_eq!(ix.from_utf16(0, 2), Some(4));
    assert_eq!(ix.to_utf16(2), (0, 0), "inside the char rounds down");
}
