//! What a contestant arriving from C++, Python, Java, Rust or the AtCoder Library searches for. The
//! left-hand names of `spec/lib/inventory.md` are the one alias table: `lower_bound` finds
//! `first_ge` (handbook/domains/stdlib.md, "Findable without knowing the name").
use std::collections::BTreeMap;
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
    /// A type or module prefix qualifies each spelling, not another alias target.
    pub owner: Option<&'a str>,
}

impl Row<'_> {
    pub fn target(&self, name: &str) -> String {
        self.owner
            .map_or_else(|| name.to_string(), |owner| format!("{owner}.{name}"))
    }
}

/// The rows of an inventory table.
pub fn rows(text: &str) -> Vec<Row<'_>> {
    fn row((n, line): (usize, &str)) -> Option<Row<'_>> {
        let inner = line.trim().strip_prefix('|')?.strip_suffix('|')?;
        let cells: Vec<&str> = inner.split('|').map(str::trim).collect();
        let [lib, from, to] = cells[..] else {
            return None;
        };
        let (owner, to) = match to.strip_prefix('`').and_then(|s| s.split_once("`: ")) {
            Some((name, rest)) if !name.contains('`') => (Some(name), rest),
            Some(_) | None => (None, to),
        };
        Some(Row {
            owner,
            spellings: code(to).map(named).filter(|n| !n.is_empty()).collect(),
            line: n + 1,
            lib: LIBS.into_iter().find(|l| *l == lib)?,
            from: code(from).map(unapplied).collect(),
        })
    }
    text.lines().enumerate().filter_map(row).collect()
}

/// A name another library has for a std item.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Foreign {
    /// `C++`, `Python`, `Java`, `Rust`, `ACL`, or `Algorithm` for a textbook's phrase.
    pub lib: &'static str,
    pub name: String,
}

/// What the table says std's `name` is called elsewhere, in table order, each once.
pub fn foreign(name: &str) -> &'static [Foreign] {
    let (owner, name) = name.rsplit_once('.').unwrap_or(("", name));
    qualified(owner, name)
}

type Table = BTreeMap<String, BTreeMap<&'static str, Vec<Foreign>>>;

/// A resolved declaration's aliases, without building a string per completion candidate.
pub fn qualified(owner: &str, name: &str) -> &'static [Foreign] {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE
        .get_or_init(table)
        .get(name)
        .and_then(|by_owner| by_owner.get(owner))
        .map_or(&[], Vec::as_slice)
}

fn table() -> Table {
    let mut table = Table::new();
    for row in rows(INVENTORY) {
        let paired = row.spellings.len() == row.from.len();
        for (i, names) in row.spellings.iter().enumerate() {
            let froms = match paired {
                true => &row.from[i..=i],
                false => &row.from[..],
            };
            for n in names {
                let aliases = table
                    .entry(n.clone())
                    .or_default()
                    .entry(row.owner.unwrap_or_default())
                    .or_default();
                for f in froms {
                    if f != n && aliases.iter().all(|had| had.name != *f) {
                        let (lib, name) = (row.lib, f.clone());
                        aliases.push(Foreign { lib, name });
                    }
                }
            }
        }
    }
    table
}

/// The names of `foreign(name)`.
pub fn aliases(name: &str) -> impl Iterator<Item = &'static str> {
    foreign(name).iter().map(|f| f.name.as_str())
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
        let first = |name| aliases(name).take(2).collect::<Vec<_>>();
        assert_eq!(first("first_ge"), ["lower_bound", "bisect_left"]);
        assert!(aliases("first_true").any(|a| a == "binary search on the answer"));
        assert!(aliases("std.seq.bsearch").any(|a| a == "partition_point"));
        assert!(aliases("Heap").any(|a| a == "priority_queue"));
        assert_eq!(first("first_gt"), ["upper_bound", "bisect_right"]);
        let lib = |name, alias| Some(foreign(name).iter().find(|f| f.name == alias)?.lib);
        assert_eq!(lib("first_ge", "lower_bound"), Some("C++"));
        assert_eq!(lib("first_ge", "bisect_left"), Some("Python"));
        assert_eq!(lib("List", "ArrayList"), Some("Java"));
        assert_eq!(lib("first_ge", "push_back"), None);
        assert!(aliases("List").any(|a| a == "ArrayList"));
        assert!(aliases("SortedSet").any(|a| a == "TreeSet"));
        assert!(aliases("SortedSet").all(|a| a != "TreeMap"));
        assert!(aliases("HashMap").all(|a| a != "HashMap"));
    }

    #[test]
    fn aliases_belong_to_the_qualified_declaration() {
        let names = |f: &'static [Foreign]| f.iter().map(|f| f.name.as_str()).collect::<Vec<_>>();
        assert_eq!(
            names(foreign("List.push")),
            ["push_back", "emplace_back", "append"]
        );
        assert!(foreign("push").is_empty());
        assert!(foreign("Heap.push").is_empty());
        assert!(foreign("min").is_empty());
        assert_eq!(names(qualified("std.seq", "min")), ["min_element"]);
        assert!(!names(foreign("List")).contains(&"append"));
        assert!(names(foreign("pow_mod")).contains(&"BigInteger.modPow"));
        assert!(
            names(foreign("rev")).contains(&"reverse"),
            "a view is a spelling"
        );
    }

    #[test]
    fn arguments_and_operators_are_not_names() {
        assert_eq!(named("SegTree(op, a, act: f)"), ["SegTree"]);
        assert_eq!(named("a.scan(+)"), ["scan"]);
        assert_eq!(named("x.inv"), ["inv"]);
        assert_eq!(unapplied("iter().rev()"), "iter.rev");
    }
}
