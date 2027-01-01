//! Share repeated token runs across otherwise different definitions. Sort
//! bounded prefixes once: equal runs of every shorter length are contiguous.
//! Each pass matches its input tokens only. A later pass can reuse an
//! earlier macro, but never a macro from its own pass or a later one.
use super::{write, Spelling, Style, Tok, C, COMPACT_WIDTH};
use std::collections::BTreeMap;

// Sampling lengths bounds both comparison work and the number of matches
// considered at each position, even for thousands of identical statements.
const WIDTHS: [usize; 12] = [64, 48, 32, 24, 16, 12, 10, 8, 6, 5, 4, 3];

struct Candidate {
    width: usize,
    body: String,
    positions: Vec<usize>,
}

/// Index only ordinary definitions, with a compact comparison key per token.
/// Keep the end tokens intact: adjacent parts print independently, so adding
/// an identifier at either end could require a new separator between parts.
#[derive(Default)]
struct Index {
    keys: Vec<usize>,
    locations: Vec<(usize, usize)>,
    boundary: Vec<bool>,
}

impl Index {
    fn new(parts: &[&mut C], shared: &[bool]) -> Self {
        let mut index = Self::default();
        let mut ids = BTreeMap::new();
        for (part, c) in parts.iter().enumerate() {
            if shared[part] {
                continue;
            }
            // The only function-like macros in these definitions are integer
            // constants. Keep the whole invocation together: the header can
            // paste a suffix onto its argument before macro expansion.
            let mut integer = false;
            for (i, t) in c.0.iter().enumerate() {
                index.boundary.push(i != 0 && !integer);
                if matches!(t, Tok::Word(w) if w == "INT64_C" || w == "UINT64_C") {
                    integer = true;
                } else if matches!(t, Tok::Punct(p) if p == ")") {
                    integer = false;
                }
                let next = ids.len();
                // A directive is unique even if its text repeats. No
                // shared run can include it or cross it, but the runtime
                // on either side is still ordinary C++.
                index.keys.push(if matches!(t, Tok::Pre(_)) {
                    usize::MAX - index.keys.len()
                } else {
                    *ids.entry(t).or_insert(next)
                });
                index.locations.push((part, i));
            }
        }
        index
    }

    fn fits(&self, at: usize, width: usize) -> bool {
        let end = at + width;
        end < self.keys.len() && self.boundary[end] && self.locations[at].0 == self.locations[end].0
    }

    /// A macro name beside another replacement always needs a space.
    /// Beside an unchanged identifier, charge only a newly introduced gap.
    /// `fits` and `boundary` guarantee both neighbors are in the same part.
    fn separators(&self, parts: &[&mut C], used: &[bool], at: usize, width: usize) -> usize {
        let (part, i) = self.locations[at];
        let word = |j: usize| matches!(parts[part].0[j], Tok::Word(_) | Tok::Name(_));
        let left = used[at - 1] || (word(i - 1) && !word(i));
        let right = used[at + width] || (word(i + width) && !word(i + width - 1));
        usize::from(left) + usize::from(right)
    }

    fn candidates(&self, parts: &[&mut C], spelling: &Spelling) -> Vec<Candidate> {
        let mut order: Vec<_> = (0..self.keys.len()).filter(|&i| self.boundary[i]).collect();
        let key = |i: usize| &self.keys[i..self.keys.len().min(i + WIDTHS[0])];
        order.sort_by_key(|&i| key(i));
        let mut runs = Vec::new();
        for width in WIDTHS {
            for group in order.chunk_by(|&a, &b| key(a).get(..width) == key(b).get(..width)) {
                if group.len() < 2 {
                    continue;
                }
                let positions: Vec<_> = group
                    .iter()
                    .copied()
                    .filter(|&i| self.fits(i, width))
                    .collect();
                if positions.len() < 2 {
                    continue;
                }
                let (part, i) = self.locations[positions[0]];
                let body = write(
                    &parts[part].0[i..i + width],
                    Style::Compact,
                    spelling,
                    &mut 0,
                    true,
                );
                if body.len() < COMPACT_WIDTH
                    && body.len() * (positions.len() - 1) > "#define  \n".len()
                {
                    runs.push(Candidate {
                        width,
                        body,
                        positions,
                    });
                }
            }
        }
        // Try the largest potential savings first. Ties keep token order.
        // Estimate a two-letter name and one separator. Charge the actual
        // name and the boundaries of surviving matches before accepting.
        runs.sort_by_key(|r| {
            std::cmp::Reverse(r.body.len().saturating_sub(3) * (r.positions.len() - 1))
        });
        runs
    }
}

pub(super) fn share(
    parts: &mut [&mut C],
    shared: &[bool],
    spelling: &mut Spelling,
    free: impl Iterator<Item = String>,
) {
    let index = Index::new(parts, shared);
    let mut used = vec![false; index.keys.len()];
    let mut replacements = BTreeMap::new();
    let mut free = free.peekable();
    for Candidate {
        width,
        body,
        mut positions,
    } in index.candidates(parts, spelling)
    {
        let name = free.peek().expect("unbounded names");
        let cost = "#define  \n".len() + name.len() + body.len();
        // A new identifier can need a space on either side.
        let saving = body.len().saturating_sub(name.len());
        if cost > COMPACT_WIDTH || saving * positions.len() <= cost {
            continue;
        }
        positions.retain(|&at| {
            let span = &mut used[at..at + width];
            if span.contains(&true) {
                return false;
            }
            span.fill(true);
            true
        });
        let spaces: usize = positions
            .iter()
            .map(|&at| index.separators(parts, &used, at, width))
            .sum();
        if saving * positions.len() <= cost + spaces {
            for at in positions {
                used[at..at + width].fill(false);
            }
            continue;
        }
        for at in positions {
            replacements.insert(at, name.clone());
        }
        spelling.macros.insert(name.clone(), body);
        free.next();
    }
    // One linear compaction per part, even for many matches in a single fn.
    let mut offset = 0;
    for (part, c) in parts.iter_mut().enumerate() {
        if index.locations.get(offset).map(|p| p.0) != Some(part) {
            continue;
        }
        c.0.retain_mut(|t| {
            let at = offset;
            offset += 1;
            if let Some(name) = replacements.remove(&at) {
                *t = Tok::Word(name);
                return true;
            }
            !used[at]
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::{lex, prepare, print};

    #[test]
    #[allow(clippy::disallowed_methods)]
    fn repeated_phrases_can_share_a_second_level_macro() {
        let mut part = C::from("constexpr int f() { int n = 0;");
        for _ in 0..512 {
            part.push("n += 1;");
        }
        part.push("return n; } static_assert(f() == 512); int main() {}");
        let spelling = prepare(&mut [&mut part], Style::Compact);
        assert!(spelling.macros.values().any(|body| lex(body)
            .iter()
            .any(|token| matches!(token, Tok::Word(name) if spelling.macros.contains_key(name)))));
        let mut code = spelling.defines();
        code.push(part);
        let source = print(&code, Style::Compact, &spelling, &mut 0);
        crate::cxx::build(source.as_bytes(), &["-std=c++17", "-x", "c++"]).unwrap();
    }

    #[test]
    #[allow(clippy::disallowed_methods)]
    fn overlapping_runs_keep_literals_and_integer_macros_intact() {
        let mut headers = C::from("#include <cstdint>\n");
        let mut part = C::from("#if 1\nconstexpr auto f() { return INT64_C(0)");
        for _ in 0..40 {
            part.push("#if 1\n + INT64_C(2) + INT64_C(-1) + sizeof(\"a,b\")");
            part.push("#endif\n");
        }
        part.push("; } static_assert(f() == 200); int main() {}");
        part.push("#endif\n");
        let original = part.clone();
        let s = prepare(&mut [&mut headers, &mut part], Style::Compact);
        assert_eq!(headers, C::from("#include <cstdint>\n"));
        // Compare the exact tokens after expanding just the new macros.
        let mut expanded = C::default();
        for t in &part.0 {
            if let Tok::Word(w) = t {
                if let Some(body) = s.macros.get(w) {
                    expanded.push(body.as_str());
                    continue;
                }
            }
            expanded.0.push(t.clone());
        }
        let compact = |c| print(c, Style::Compact, &s, &mut 0);
        assert_eq!(lex(&compact(&expanded)), lex(&compact(&original)));
        let mut code = headers;
        code.push(s.defines());
        code.push(part);
        let source = compact(&code);
        assert!(source.len() < compact(&original).len());
        crate::cxx::build(source.as_bytes(), &["-std=c++17", "-x", "c++"]).unwrap();
    }
}
