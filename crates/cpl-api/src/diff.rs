//! The smallest line edits that turn one text into another, so formatting moves the editor's
//! cursor and marks only where the text changed.
use cpl_diag::Span;

/// Above this many line pairs the changed middle is replaced in one edit.
const MAX_PAIRS: usize = 1 << 22;

/// Edits on `old`, sorted and disjoint, whose application gives `new`; each replaces whole
/// lines.
pub(crate) fn line_edits(old: &str, new: &str) -> Vec<(Span, String)> {
    let a: Vec<&str> = old.split_inclusive('\n').collect();
    let b: Vec<&str> = new.split_inclusive('\n').collect();
    let pre = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let suf = (a[pre..].iter().rev())
        .zip(b[pre..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (a, b) = (&a[pre..a.len() - suf], &b[pre..b.len() - suf]);
    let base: usize = old.split_inclusive('\n').take(pre).map(str::len).sum();
    let mut at = vec![base as u32];
    for line in a {
        at.push(at[at.len() - 1] + line.len() as u32);
    }
    let edit =
        |i0: usize, i: usize, j0: usize, j: usize| (Span::new(at[i0], at[i]), b[j0..j].concat());
    if a.len().saturating_mul(b.len()) > MAX_PAIRS {
        return (a.len() + b.len() > 0)
            .then(|| edit(0, a.len(), 0, b.len()))
            .into_iter()
            .collect();
    }
    let (n, m) = (a.len(), b.len());
    let mut kept = vec![0u32; (n + 1) * (m + 1)];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            kept[i * (m + 1) + j] = match a[i] == b[j] {
                true => kept[(i + 1) * (m + 1) + j + 1] + 1,
                false => kept[(i + 1) * (m + 1) + j].max(kept[i * (m + 1) + j + 1]),
            };
        }
    }
    let mut out = Vec::new();
    let (mut i, mut j, mut open) = (0, 0, None);
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            if let Some((i0, j0)) = open.take() {
                out.push(edit(i0, i, j0, j));
            }
            (i, j) = (i + 1, j + 1);
            continue;
        }
        open.get_or_insert((i, j));
        if j < m && (i == n || kept[i * (m + 1) + j + 1] >= kept[(i + 1) * (m + 1) + j]) {
            j += 1;
        } else {
            i += 1;
        }
    }
    out.extend(open.map(|(i0, j0)| edit(i0, n, j0, m)));
    out
}

#[cfg(test)]
mod tests {
    use super::line_edits;

    fn apply(old: &str, edits: &[(cpl_diag::Span, String)]) -> String {
        let mut out = old.to_string();
        for (span, text) in edits.iter().rev() {
            out.replace_range(span.start as usize..span.end as usize, text);
        }
        out
    }

    #[test]
    fn edits_rebuild_the_new_text_and_touch_only_changed_lines() {
        let cases = [
            ("", ""),
            ("a\n", "a\n"),
            ("", "a\n"),
            ("a\n", ""),
            ("a\nb\nc\n", "a\nB\nc\n"),
            ("a\nb\nc\nd\n", "x\nb\nc\ny\n"),
            ("a\nb", "a\nb\n"),
            ("a\nb\nc\n", "c\nb\na\n"),
            ("a\n\n\nb\n", "a\n\nb\n"),
        ];
        for (old, new) in cases {
            let edits = line_edits(old, new);
            assert_eq!(apply(old, &edits), new, "{old:?} -> {new:?}");
            assert!(
                edits.windows(2).all(|w| w[0].0.end < w[1].0.start),
                "{edits:?}"
            );
        }
        let two = line_edits("a\nb\nc\nd\n", "x\nb\nc\ny\n");
        assert_eq!(two.len(), 2);
        assert_eq!(line_edits("a\nb\n", "a\nb\n"), vec![]);
    }
}
