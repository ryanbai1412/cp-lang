//! What a contestant arriving from C++, Python, Java, Rust or the AtCoder Library searches for. The
//! left-hand names of `spec/lib/inventory.md` are the one alias table: `lower_bound` finds
//! `first_ge` (handbook/domains/stdlib.md, "Findable without knowing the name").
use std::sync::OnceLock;

/// The table, compiled in so `cpl doc` needs no checkout.
pub const INVENTORY: &str = include_str!("../../../spec/lib/inventory.md");

const LIBS: [&str; 6] = ["C++", "Python", "Java", "Rust", "ACL", "Algorithm"];

/// One operation of the table.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Row<'a> {
    /// The 1-based line it is on.
    pub line: usize,
    pub lib: &'a str,
    /// What it is called there, arguments dropped: `lower_bound`, `math.comb`.
    pub from: Vec<String>,
    /// The std names each backticked CP Lang spelling uses: `[["first_ge"]]`, `[["Heap"]]`.
    /// With as many spellings as `from` names, the `i`th spells the `i`th.
    pub spellings: Vec<Vec<String>>,
}

/// The rows of an inventory table.
pub fn rows(text: &str) -> Vec<Row<'_>> {
    let row = |(n, line): (usize, &str)| {
        let inner = line.trim().strip_prefix('|')?.strip_suffix('|')?;
        let cells: Vec<&str> = inner.split('|').map(str::trim).collect();
        let [lib, from, to] = cells[..] else {
            return None;
        };
        Some(Row {
            line: n + 1,
            lib: LIBS.into_iter().find(|l| *l == lib)?,
            from: code(from).map(unapplied).collect(),
            spellings: code(to).map(named).filter(|n| !n.is_empty()).collect(),
        })
    };
    text.lines().enumerate().filter_map(row).collect()
}

/// What the table says std's `name` is called elsewhere, in table order, each once.
pub fn aliases(name: &str) -> &'static [String] {
    static BY_NAME: OnceLock<Vec<(String, Vec<String>)>> = OnceLock::new();
    let table = BY_NAME.get_or_init(|| {
        let mut table: Vec<(String, Vec<String>)> = Vec::new();
        for row in rows(INVENTORY) {
            let paired = row.spellings.len() == row.from.len();
            for (i, names) in row.spellings.iter().enumerate() {
                let froms = match paired {
                    true => &row.from[i..=i],
                    false => &row.from[..],
                };
                for n in names {
                    let at = match table.iter().position(|(t, _)| t == n) {
                        Some(at) => at,
                        None => {
                            table.push((n.clone(), Vec::new()));
                            table.len() - 1
                        }
                    };
                    for f in froms {
                        if f != n && !table[at].1.contains(f) {
                            table[at].1.push(f.clone());
                        }
                    }
                }
            }
        }
        table
    });
    table
        .iter()
        .find(|(n, _)| n == name)
        .map_or(&[], |(_, a)| a)
}

/// Whether some std module declares `name` at its top level, as `seq` does `rev`: the item a
/// table spelling of that name means, over the members of types that share it (`Monoid.rev`).
pub fn module_level(name: &str) -> bool {
    static NAMES: OnceLock<std::collections::BTreeSet<&'static str>> = OnceLock::new();
    let names = NAMES.get_or_init(|| {
        let decl = |line: &'static str| {
            let mut line = line;
            while let Some(after) = line.strip_prefix('@') {
                line = after.split_once(' ')?.1;
            }
            let rest = line.strip_prefix("pub ")?;
            let rest = ["fn ", "struct ", "enum ", "trait ", "type ", "const "]
                .iter()
                .find_map(|k| rest.strip_prefix(k))?;
            let end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            Some(&rest[..end])
        };
        (crate::TEXTS.iter())
            .flat_map(|(_, text)| text.lines().filter_map(decl))
            .collect()
    });
    names.contains(name)
}

fn code(cell: &str) -> impl Iterator<Item = &str> {
    cell.split('`').skip(1).step_by(2)
}

/// `pow(a, b, m)` -> `pow`, `iter().rev()` -> `iter.rev`.
fn unapplied(span: &str) -> String {
    let mut depth = 0;
    let mut out = String::new();
    for c in span.chars() {
        if c == '(' {
            depth += 1;
        } else if c == ')' {
            depth -= 1;
        } else if depth == 0 {
            out.push(c);
        }
    }
    out
}

/// The names a spelling uses: a member after `.`, a fn before `(`, or a type. Parameters and
/// operators (`SegTree(op, a, act: f)`, `scan(+)`) are not names.
fn named(span: &str) -> Vec<String> {
    let bytes = span.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut out = Vec::new();
    let mut depth = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'(' {
            depth += 1;
        } else if bytes[i] == b')' {
            depth -= 1;
        }
        if depth > 0
            || !(bytes[i].is_ascii_alphabetic() || bytes[i] == b'_')
            || (i > 0 && word(bytes[i - 1]))
        {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && word(bytes[i]) {
            i += 1;
        }
        let upper = bytes[start].is_ascii_uppercase();
        let member = start > 0 && bytes[start - 1] == b'.';
        if upper || member || bytes.get(i) == Some(&b'(') {
            out.push(span[start..i].to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_row_names_its_std_spelling() {
        let rows = rows(INVENTORY);
        assert!(rows.len() > 50);
        assert!(
            rows.iter()
                .all(|r| !r.from.is_empty() && !r.spellings.is_empty()),
            "{rows:?}"
        );
        assert_eq!(aliases("first_ge")[..2], ["lower_bound", "bisect_left"]);
        assert!(aliases("first_ge").contains(&"binary search".to_string()));
        assert!(aliases("bsearch").contains(&"partition_point".to_string()));
        assert!(aliases("Heap").contains(&"priority_queue".to_string()));
        assert_eq!(aliases("first_gt")[..2], ["upper_bound", "bisect_right"]);
        assert!(aliases("List").contains(&"ArrayList".to_string()));
        assert!(aliases("SortedSet").contains(&"TreeSet".to_string()));
        assert!(!aliases("SortedSet").contains(&"TreeMap".to_string()));
        assert!(aliases("HashMap").is_empty() || !aliases("HashMap").contains(&"HashMap".into()));
    }

    #[test]
    fn a_name_is_module_level_where_a_module_declares_it() {
        assert!(module_level("rev"), "`@get pub fn rev` in std.seq");
        assert!(module_level("first_ge"));
        assert!(!module_level("max_flow"), "only `FlowGraph.max_flow`");
    }

    #[test]
    fn arguments_and_operators_are_not_names() {
        assert_eq!(named("SegTree(op, a, act: f)"), ["SegTree"]);
        assert_eq!(named("a.scan(+)"), ["scan"]);
        assert_eq!(named("x.inv"), ["inv"]);
        assert_eq!(unapplied("iter().rev()"), "iter.rev");
    }
}
