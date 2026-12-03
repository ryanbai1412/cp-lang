//! `LineIndex` round trips on texts with every line break, astral and combining chars, and
//! empty lines (`api.line-index`).
use super::LineIndex;

fn index(s: &str) -> LineIndex {
    LineIndex::new(s)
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

/// Texts of `n` pieces drawn from line breaks of every kind, astral, wide and combining
/// chars, and empty lines, by a fixed xorshift so a failure replays.
fn generated(seed: u64, n: usize) -> String {
    const PIECES: [&str; 9] = ["a", "é", "𝄞", "x\u{301}", "\n", "\r", "\r\n", "\n\n", " "];
    let mut x = seed.max(1);
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            PIECES[(x % PIECES.len() as u64) as usize]
        })
        .collect()
}

/// Each char's line and columns counted the slow way: a `\r\n` is one break.
fn walked(t: &str) -> Vec<(u32, (u32, u32, u32))> {
    let (mut line, mut col8, mut col16) = (0, 0, 0);
    let mut out = Vec::new();
    let mut chars = t.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        out.push((at as u32, (line, col8, col16)));
        let crlf = c == '\r' && chars.peek().map(|p| p.1) == Some('\n');
        if crlf {
            out.push((at as u32 + 1, (line, col8, col16)));
            chars.next();
        }
        if c == '\n' || c == '\r' {
            (line, col8, col16) = (line + 1, 0, 0);
        } else {
            col8 += c.len_utf8() as u32;
            col16 += c.len_utf16() as u32;
        }
    }
    out.push((t.len() as u32, (line, col8, col16)));
    out
}

/// `api.line-index`: on generated texts every offset maps to the line and columns counted
/// char by char, both encodings map back, and positions out of range clamp or are `None`.
#[test]
fn generated_texts_round_trip_in_both_encodings() {
    for seed in 1..400 {
        let t = generated(seed, (seed % 40) as usize);
        let ix = index(&t);
        let walk = walked(&t);
        assert_eq!(ix.line_count(), walk.last().unwrap().1 .0 + 1, "{t:?}");
        for &(at, (line, col8, col16)) in &walk {
            assert_eq!(ix.line_col(at), (line, col8), "{t:?} utf8 at {at}");
            assert_eq!(ix.to_utf16(at), (line, col16), "{t:?} utf16 at {at}");
            assert_eq!(ix.line_of(at), line, "{t:?} line at {at}");
            let want = ix.settle(at);
            assert_eq!(ix.from_utf8(line, col8), Some(want), "{t:?} back utf8 {at}");
            assert_eq!(
                ix.from_utf16(line, col16),
                Some(want),
                "{t:?} back utf16 {at}"
            );
        }
        let last = ix.line_count() - 1;
        let end = t.len() as u32;
        assert_eq!(ix.line_col(u32::MAX), ix.line_col(end), "{t:?}");
        assert_eq!(
            ix.from_utf16(last, u32::MAX),
            ix.line_range(last).map(|r| r.1)
        );
        assert_eq!(ix.from_utf8(last + 1, 0), None, "{t:?}");
        assert_eq!(ix.from_utf16(u32::MAX, u32::MAX), None, "{t:?}");
    }
}
